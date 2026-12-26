//! Why a file is not shown, in words for a person.
use jsr_office::form::Form;
use jsr_scans::drawing::Viewed;

pub const NO_PAGE: &str = "This page can’t be shown here.";
pub const NO_SLIDE: &str = "This slide can’t be shown here.";
/// Only the time was missing: a word about this computer now, none about the file.
pub const SLOW_PAGE: &str = "This page takes too long to open.";
pub const SLOW_SLIDE: &str = "This slide takes too long to open.";
/// Other files had every helper for as long as somebody waits.
pub const BUSY: &str = "This file has to wait for others that are opening.";
pub const NO_FILE: &str = "This file can’t be shown here.";
pub const UNHEARD: &str = "No words were heard in this recording.";
pub const LOCKED: &str = "Locked with a password";
pub const DAMAGED: &str = "This file can’t be shown. It may be damaged.";
/// The helper ended over it or took too long: no word about the file itself.
pub const STOPPED: &str = "This file couldn’t be shown. It may be too large.";
pub const UNREAD: &str = "This file has not been read yet.";
pub const ELSEWHERE: &str = "This file is not stored on this computer.";
pub const TOO_LARGE: &str = "This file is too large to show here.";
/// It stopped the window before.
pub const TOO_HEAVY: &str = "This file is too heavy to show here.";
/// Why a file that is at its place, and the one that was found, can't be shown.
pub fn reason(outcome: &str) -> &'static str {
    if jsr_engine::plant("desktop-refusal-without-reason") {
        return NO_FILE;
    }
    match outcome {
        "failed encrypted with a password" => LOCKED,
        "not on this machine" => ELSEWHERE,
        "waiting" => UNREAD,
        o if o.starts_with("unopened ") => UNREAD,
        o if o.starts_with("over ") => TOO_LARGE,
        o if o.starts_with("failed time bound") => STOPPED,
        o if o.starts_with("failed ") => DAMAGED,
        _ => NO_FILE,
    }
}

/// A video without a picture is whole all the same.
pub fn unseen(why: &str) -> &'static str {
    if why == jsr_scans::film::NO_PICTURE && !jsr_engine::plant("desktop-sound-called-damaged") {
        crate::preview::UNSEEN
    } else {
        DAMAGED
    }
}

/// The same where the helper was asked: only a file it could not take apart may be damaged. One
/// it ended over, or took too long for, may as well be whole.
pub fn unshown(answer: Option<&Viewed>, outcome: &str) -> &'static str {
    let refused = matches!(answer, Some(Viewed::Failed(_)))
        || jsr_engine::plant("desktop-whole-file-called-damaged");
    match reason(outcome) {
        NO_FILE if refused => DAMAGED,
        NO_FILE => STOPPED,
        why => why,
    }
}

/// Nothing is shown because nothing could be read, not because the file has no words.
pub fn unread(form: &Form, outcome: &str) -> bool {
    form.blocks.is_empty() && !["full", "no-text"].contains(&outcome) && !outcome.starts_with("cut")
}
