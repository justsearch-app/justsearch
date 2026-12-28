//! How a full run divides its time between the kinds of work, and in which order it takes them.
//! The run asks here (`slice`, `slice_work`), and so does the forecast that plays the next runs
//! forward (`ahead`): what is changed here changes both.
use crate::WorkStage;
use std::time::Duration;

/// The turns of a full run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Files,
    /// The short texts before the scans.
    EarlyTexts,
    Scans,
    Texts,
    /// Time that is left goes back to the files, then to the scans and the texts.
    FilesAgain,
    ScansAgain,
    TextsAgain,
    /// Files that wait for nothing are looked at once more.
    Checks,
    Pictures,
    Sounds,
    /// What pictures and recordings left over is for the long texts.
    LongTexts,
    Photos,
    PhotoTexts,
    /// Long videos, at more places than every video has.
    Scenes,
}
use Turn::*;

/// One after the other. A run may leave turns out, never take them in another order:
/// `Slice::work` holds it to that in every test.
pub(crate) const ORDER: [Turn; 14] = [
    Files, EarlyTexts, Scans, Texts, FilesAgain, ScansAgain, TextsAgain, Checks, Pictures, Sounds,
    LongTexts, Photos, PhotoTexts, Scenes,
];

impl Turn {
    pub fn stage(self) -> WorkStage {
        match self {
            Files | FilesAgain | Checks => WorkStage::Reading,
            Scans | ScansAgain => WorkStage::Recognition,
            EarlyTexts | Texts | TextsAgain | LongTexts | PhotoTexts => WorkStage::Vectors,
            Pictures => WorkStage::Looks,
            Sounds => WorkStage::Listening,
            Photos => WorkStage::Photos,
            Scenes => WorkStage::Scenes,
        }
    }
}

/// The first reading of files gets one of so many parts, so that older work gets on.
pub(crate) fn files(scans: bool, texts: bool) -> u32 {
    1 + u32::from(scans) + 3 * u32::from(texts)
}

/// The turn before the scans starts the model once more than needed. With less time than this
/// left the start could take what the scans and the other vectors need to get on.
pub(crate) const EARLY: Duration = Duration::from_secs(60);
/// That turn gets one of so many parts.
pub(crate) const EARLY_TEXTS: u32 = 2;

/// Scans get a fifth of the time while vectors wait. Where an early turn took up to half of it,
/// half of the rest is at least as much.
pub(crate) fn scans(texts: bool, early: bool) -> u32 {
    match (texts, early) {
        (false, _) => 1,
        (true, true) => 2,
        (true, false) => 5,
    }
}

/// One of the last stages gets no more than this of a whole slice.
pub(crate) fn last(whole: Duration) -> Duration {
    whole / 3
}

/// So long the meaning of long texts goes on: the last stages that wait keep their parts of the
/// slice, or an equal part of what is left of it.
pub(crate) fn long_texts(whole: Duration, left: Duration, waiting: u32) -> Duration {
    left.saturating_sub(last(whole) * waiting)
        .max(left / (waiting + 1))
}
