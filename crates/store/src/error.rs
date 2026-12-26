use std::{fmt, io};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Refused,
    Locked,
    Damaged,
    Gone,
    Full,
    Io,
    Usage,
    AnotherForm,
}
impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::AnotherForm => "form",
            Self::Locked => "locked",
            Self::Damaged => "damaged",
            Self::Gone => "gone",
            Self::Full => "full",
            Self::Io => "io",
            Self::Usage => "usage",
        }
    }
}
#[derive(Debug)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
    pub(crate) newer_form: bool,
    /// An `Io` error that says a name to be created is there already.
    pub(crate) exists: bool,
    /// An `Io` error by which Windows may mean a file that is just being removed.
    pub(crate) maybe_removed: bool,
}
impl Error {
    /// A checked header actually names a later format. Other unsupported
    /// forms (including earlier ones) keep their ordinary diagnostics.
    pub fn is_newer_form(&self) -> bool {
        self.newer_form
    }

    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            newer_form: false,
            exists: false,
            maybe_removed: false,
        }
    }
    pub(crate) fn exists(message: impl Into<String>) -> Self {
        Self {
            exists: true,
            ..Self::new(Kind::Io, message)
        }
    }
    pub(crate) fn damage(message: impl Into<String>) -> Self {
        Self::new(Kind::Damaged, message)
    }
    pub(crate) fn usage(message: impl Into<String>) -> Self {
        Self::new(Kind::Usage, message)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind.word(), self.message)
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        let kind = match e.kind() {
            // Windows: the bytes are locked by another, as a creator holds its first file.
            _ if jsr_sys::lock_violation(&e) => Kind::Locked,
            io::ErrorKind::NotFound => Kind::Gone,
            io::ErrorKind::UnexpectedEof => Kind::Damaged,
            io::ErrorKind::StorageFull => Kind::Full,
            _ => Kind::Io,
        };
        Self {
            exists: e.kind() == io::ErrorKind::AlreadyExists,
            maybe_removed: cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied,
            ..Self::new(kind, e.to_string())
        }
    }
}
impl From<jsr_record::Damage> for Error {
    fn from(e: jsr_record::Damage) -> Self {
        Self::damage(e.to_string())
    }
}
pub type Result<T> = std::result::Result<T, Error>;
