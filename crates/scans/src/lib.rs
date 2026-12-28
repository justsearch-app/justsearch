//! The recognition stage: page decisions, attempts, portions and composition over a ledger
//! the index lends (`ledger`), with the runner's owner, the bounded page-drawing route and the
//! supplied model's identity it uses.
use std::{ffi::OsString, fmt, io, path::PathBuf};

mod ahead;
pub mod cheap;
mod decide;
pub mod drawing;
pub mod film;
pub mod json;
pub mod ledger;
pub mod page_mark;
pub mod photo;
pub mod playing;
mod reading;
pub mod runner;
pub mod scan_model;
pub mod signs;
mod stage;
#[cfg(test)]
mod tests;
pub use decide::{NOT_SUPPLIED, WAITING, attachments, given_up_before, waiting_reason};
pub use ledger::{Coverage, Ledger, Opened, Place, Records};
pub use stage::photo_pages::{
    Failed, Looked, photo_for, photo_key, photo_maker, photo_settled, second_look,
};
pub use stage::{
    Drawer, Helper, Pages, Recognizer, Session, check, preferred_key, read_ahead, recognize,
    relist_key, served_model, winner_key,
};

/// What failed: damage in what a record said, a caller's mistake, the owner's own
/// failure (an operation error, such as an allocation it could not make), or the system.
#[derive(Debug)]
pub enum Error {
    Damaged(String),
    Usage(String),
    Operation(String),
    Io(io::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged(m) | Self::Usage(m) | Self::Operation(m) => f.write_str(m),
            Self::Io(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<jsr_record::Damage> for Error {
    fn from(e: jsr_record::Damage) -> Self {
        Self::Damaged(e.to_string())
    }
}
/// The stage's failure: its own, or the ledger's, which passes through unchanged.
#[derive(Debug)]
pub enum StageError<E> {
    Own(Error),
    Ledger(E),
}
impl<E> From<Error> for StageError<E> {
    fn from(e: Error) -> Self {
        Self::Own(e)
    }
}
impl<E> From<jsr_record::Damage> for StageError<E> {
    fn from(e: jsr_record::Damage) -> Self {
        Self::Own(e.into())
    }
}
impl<E> From<io::Error> for StageError<E> {
    fn from(e: io::Error) -> Self {
        Self::Own(e.into())
    }
}
pub type Result<T> = std::result::Result<T, Error>;
/// Trouble with a program or the computer. Only what is read from the index itself can be
/// damage: that word sends a person to make the whole index again.
pub(crate) fn trouble(message: impl Into<String>) -> Error {
    if plant("reader-failure-is-damage") {
        return damage(message);
    }
    Error::Operation(message.into())
}
pub(crate) fn damage(message: impl Into<String>) -> Error {
    Error::Damaged(message.into())
}
pub(crate) fn usage(message: impl Into<String>) -> Error {
    Error::Usage(message.into())
}

/// The bounds this part uses, as the caller set them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub file_bytes: u64,
    pub chars: usize,
    pub memory_bytes: usize,
    pub ms: u64,
    pub pixels: u64,
}
impl Bounds {
    /// The three bounds a reader's record key names, as the engine writes them.
    pub fn key(&self) -> String {
        format!(
            "chars={};file-bytes={};memory-bytes={}",
            self.chars, self.file_bytes, self.memory_bytes
        )
    }
    /// The bounds a drawing helper is started with.
    pub fn arguments(&self) -> Vec<String> {
        vec![
            format!("chars={}", self.chars),
            format!("file-bytes={}", self.file_bytes),
            format!("memory-bytes={}", self.memory_bytes),
            format!("ms={}", self.ms),
        ]
    }
}
/// What the stage needs: the bounds, the supplied models and runtime, an explicit runner
/// program, the recognition threads, the drawing helper's command and the store's two limits
/// on one record.
#[derive(Clone, Debug)]
pub struct Options {
    pub bounds: Bounds,
    pub models: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub runner: Option<PathBuf>,
    pub threads: usize,
    pub helper: Vec<OsString>,
    pub max_item_bytes: usize,
    pub upkeep_bytes: u64,
    /// Which reader recognises pages (README, "Routes"), and the cheap reader's settings.
    pub route: Route,
    pub cheap: Option<cheap::Settings>,
    /// No recognition option was given: a PDF page whose native reading holds no index word,
    /// in a place serving no composition of its content, is read by the cheap reader of
    /// `cheap::default_reader` (README, "The default reading"). Not an explicit request.
    pub default: bool,
    /// The own reader looks at photographed pages again after this run's Tesseract
    /// (`second_look`).
    pub second: bool,
}
/// The one reader of a run: the heavy reader (the default) or the cheap one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Heavy,
    Cheap,
}
impl Route {
    /// Whether a composition of this model is what the route reads now, in these languages.
    pub fn serves(self, maker: &str, language: Option<&str>) -> bool {
        match self {
            // Read by this program's steps, as below: without the further readers a scan may
            // have come out blank.
            Self::Heavy => {
                own(maker) == Some(scan_model::RECOGNIZE)
                    || own(maker).is_some() && crate::plant("own-earlier-steps-served")
            }
            // A photographed page the own reader took over for these languages (`second_look`).
            Self::Cheap
                if language.is_some_and(|l| photo_for(maker, l))
                    && !crate::plant("photo-pages-read-back") =>
            {
                true
            }
            Self::Cheap => {
                let stored = maker.split(';').find_map(|s| s.strip_prefix("language="));
                // Read by this program's steps (an edition `-r…`/`-p…` or `-x` may follow
                // them); an earlier version's text is read again once.
                let steps = maker
                    .strip_prefix("tesseract ")
                    .and_then(|v| v.split([';', '-']).next());
                jsr_record::cheap_maker(maker)
                    && (steps == Some(cheap::VERSION) || crate::plant("earlier-steps-served"))
                    && language
                        .is_some_and(|l| stored == Some(&*cheap::recorded_language(maker, l)))
            }
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Heavy => "heavy",
            Self::Cheap => "cheap",
        }
    }
}
/// The version of the steps by which the own reader made a text, if it did.
fn own(maker: &str) -> Option<&str> {
    let fields = maker.strip_prefix("ppocr6-small;")?;
    // An edition `-r…`/`-p…` may follow the version.
    let version = fields
        .split(';')
        .find_map(|s| s.strip_prefix("recognize="))?;
    version.split('-').next()
}
/// A page read by an earlier version of a reader's steps: the next full run with that reader
/// reads it once more (`Route::serves`); until then its text stays served.
pub fn earlier_steps(maker: &str) -> bool {
    let steps = maker
        .strip_prefix("tesseract ")
        .and_then(|v| v.split([';', '-']).next());
    jsr_record::cheap_maker(maker) && steps.is_some_and(|s| s != cheap::VERSION)
        || own(maker).is_some_and(|s| s != scan_model::RECOGNIZE)
}
impl Options {
    /// This run was given what its route needs: models and runtime for the heavy reader, the
    /// cheap reader's settings for the cheap one.
    pub fn explicit(&self) -> bool {
        match self.route {
            Route::Heavy => self.models.is_some() && self.runtime.is_some(),
            Route::Cheap => self.cheap.is_some(),
        }
    }
}

/// Reserved failure reply from a container drawing after snapshot confirmation.
pub const LIST_MISMATCH: &str = "attachment list differs";

pub fn container(kind: &str) -> bool {
    matches!(kind, "mail" | "mbox" | "msg" | "zip")
}

pub fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}
