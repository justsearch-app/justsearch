//! The errors of the promised forms.
use crate::SearchError;
use jsr_engine::{Kind as EngineKind, json::Obj};
use std::fmt;

/// What went wrong, as the promised forms name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Usage,
    NoIndex,
    Damaged,
    OtherForm,
    Locked,
    NoSuchFolder,
    NoSuchFile,
    /// With a hit's `version`: the file left the index.
    Gone,
    /// A further portion whose commit is no longer there.
    Portion,
    Failed,
}

impl ErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Usage => "usage",
            Self::NoIndex => "no-index",
            Self::Damaged => "damaged",
            Self::OtherForm => "other-form",
            Self::Locked => "locked",
            Self::NoSuchFolder => "no-such-folder",
            Self::NoSuchFile => "no-such-file",
            Self::Gone => "gone",
            Self::Portion => "portion",
            Self::Failed => "failed",
        }
    }

    /// The exit status the commands give it, as they did before the promised forms.
    pub fn exit(self) -> u8 {
        match self {
            Self::Usage | Self::NoSuchFolder => 64,
            Self::Damaged => 2,
            Self::Locked => 3,
            Self::Portion => 6,
            _ => 1,
        }
    }
}

/// An error of a library call: its kind and one line of plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
    /// The engine's kind, for an error the engine gave.
    engine: Option<EngineKind>,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        let message: String = message.into();
        Self {
            kind,
            message: one_line(&message),
            engine: None,
        }
    }

    /// The engine's error as the commands give it outside the promised forms.
    pub fn into_engine(self) -> jsr_engine::Error {
        let kind = self.engine.unwrap_or(match self.kind {
            ErrorKind::Usage | ErrorKind::NoSuchFolder => EngineKind::Usage,
            ErrorKind::Damaged => EngineKind::Damaged,
            ErrorKind::OtherForm => EngineKind::AnotherForm,
            ErrorKind::Locked => EngineKind::Locked,
            ErrorKind::NoIndex => EngineKind::Refused,
            ErrorKind::Gone => EngineKind::Gone,
            _ => EngineKind::Io,
        });
        jsr_engine::Error::new(kind, self.message)
    }

    /// The promised error object, `{"error": {"kind": …, "message": …}}`, with `before` first.
    pub fn json_obj(&self, before: Obj) -> Obj {
        before.raw(
            "error",
            &Obj::new()
                .str("kind", self.kind.name())
                .str("message", &self.message)
                .finish(),
        )
    }

    pub fn json(&self) -> String {
        self.json_obj(Obj::new()).finish()
    }
}

fn one_line(text: &str) -> String {
    text.split(['\r', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<jsr_engine::Error> for Error {
    fn from(error: jsr_engine::Error) -> Self {
        let kind = match error.kind {
            EngineKind::Usage => ErrorKind::Usage,
            EngineKind::Damaged => ErrorKind::Damaged,
            EngineKind::AnotherForm => ErrorKind::OtherForm,
            EngineKind::Locked => ErrorKind::Locked,
            EngineKind::Refused if error.message == crate::personal::NO_INDEX => ErrorKind::NoIndex,
            _ => ErrorKind::Failed,
        };
        Self {
            engine: Some(error.kind),
            ..Self::new(kind, error.message)
        }
    }
}

impl From<SearchError> for Error {
    fn from(error: SearchError) -> Self {
        match error {
            SearchError::Index(error) => error.into(),
            SearchError::Restart(message) => Self::new(ErrorKind::Portion, message),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        jsr_engine::Error::from(error).into()
    }
}
