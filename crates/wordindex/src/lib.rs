//! Pure positional word pieces. Storage, tokenization and live totals belong to the caller.
mod alternates;
pub use alternates::{live_marked_spellings_while, live_spellings_while};
mod build;
mod codec;
mod merge;
mod search;

pub use build::{Batch, build};
pub use merge::merge;
pub use search::{
    Candidate, Hit, Query, Totals, document_frequencies, each_match, each_match_with_counts,
    live_word_presence, positions, search, search_by, unique_live_candidate,
    unique_live_candidate_while,
};
use std::collections::BTreeSet;
use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Invalid(String),
    AnotherForm,
    /// Written by a newer program.
    NewerForm,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Invalid(s) => write!(f, "word piece: {s}"),
            Self::AnotherForm => write!(f, "word piece is of another form"),
            Self::NewerForm => write!(f, "word piece is of a newer form"),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;
pub(crate) fn invalid(message: &str) -> Error {
    Error::Invalid(message.to_owned())
}
pub(crate) fn plant(name: &str) -> bool {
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

/// Must fill the whole buffer or return an error. Bytes and length must stay fixed while open.
pub trait ReadAt {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn read_at(&self, position: u64, bytes: &mut [u8]) -> io::Result<()>;
}
impl ReadAt for [u8] {
    fn len(&self) -> u64 {
        self.len() as u64
    }
    fn read_at(&self, position: u64, bytes: &mut [u8]) -> io::Result<()> {
        let start = usize::try_from(position).map_err(|_| io::ErrorKind::UnexpectedEof)?;
        let end = start
            .checked_add(bytes.len())
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        let input = self.get(start..end).ok_or(io::ErrorKind::UnexpectedEof)?;
        bytes.copy_from_slice(input);
        Ok(())
    }
}
impl ReadAt for Vec<u8> {
    fn len(&self) -> u64 {
        self.len() as u64
    }
    fn read_at(&self, position: u64, bytes: &mut [u8]) -> io::Result<()> {
        self.as_slice().read_at(position, bytes)
    }
}
impl ReadAt for &[u8] {
    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }
    fn read_at(&self, position: u64, bytes: &mut [u8]) -> io::Result<()> {
        (*self).read_at(position, bytes)
    }
}
/// Appends every byte or returns an error. On an error the caller discards the partial output.
pub trait Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()>;
}
impl Sink for Vec<u8> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.extend_from_slice(bytes);
        Ok(())
    }
}

/// Every default is a guess. Use smaller limits in checks and caller policy for builds.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub piece_bytes: u64,
    pub documents: u32,
    pub terms: u32,
    pub identity_bytes: u32,
    pub word_bytes: u32,
    pub field_words: u32,
    pub io_bytes: usize,
    pub results: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            piece_bytes: 16 * 1024 * 1024 * 1024,
            documents: 10_000_000,
            terms: 10_000_000,
            identity_bytes: 65_536,
            word_bytes: 65_536,
            field_words: 10_000_000,
            io_bytes: 65_536,
            results: 10_000,
        }
    }
}
impl Limits {
    fn validate(self) -> Result<()> {
        if self.io_bytes == 0 {
            return Err(invalid("zero I/O block size"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Word {
    pub text: String,
    pub position: u32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Document {
    pub identity: Vec<u8>,
    pub name: Vec<Word>,
    pub body: Vec<Word>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentInfo {
    pub identity: Vec<u8>,
    pub lengths: [u32; 2],
}

/// Opening reads just the magic and footer. Records are checked when read; `check` reads all.
#[derive(Clone, Copy)]
pub struct Piece<'a> {
    source: &'a dyn ReadAt,
    limits: Limits,
    doc_table: u64,
    term_table: u64,
    documents: u32,
    terms: u32,
}
impl<'a> Piece<'a> {
    pub fn open(source: &'a dyn ReadAt, limits: Limits) -> Result<Self> {
        codec::open(source, limits)
    }
    pub fn document_count(&self) -> u32 {
        self.documents
    }
    pub fn term_count(&self) -> u32 {
        self.terms
    }
    /// Up to 17 strictly longer dictionary terms, from the first entry at this
    /// prefix. Never scans all documents or postings for search-as-you-type.
    pub fn starting_terms(&self, prefix: &str) -> Result<Vec<String>> {
        if prefix.is_empty() {
            return Ok(Vec::new());
        }
        let (mut lo, mut hi) = (0, self.terms);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if codec::term(self, mid)?.word.as_str() < prefix {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut found = Vec::new();
        for at in lo..self.terms {
            let t = codec::term(self, at)?.word;
            if !t.starts_with(prefix) {
                break;
            }
            if t != prefix {
                found.push(t)
            }
            if found.len() == 17 {
                break;
            }
        }
        Ok(found)
    }
    pub fn document(&self, document: u32) -> Result<DocumentInfo> {
        codec::document(self, document)
    }
    pub fn find_document(&self, identity: &[u8]) -> Result<Option<u32>> {
        let (mut lo, mut hi) = (0, self.documents);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match codec::identity(self, mid)?.as_slice().cmp(identity) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(Some(mid)),
            }
        }
        Ok(None)
    }
    /// Full structural, checksum, ordering and exact field-length validation.
    pub fn check(&self) -> Result<()> {
        codec::check(self)
    }
}
/// Which documents of a piece are replaced or removed. The caller keeps them however it likes;
/// a piece is searched and merged through them, so they may be loaded while it is read.
pub trait Marks {
    fn contains(&self, document: u32) -> Result<bool>;
    /// How many documents are marked, without loading them.
    fn count(&self) -> u64;
    /// Whether a document numbered `documents` or higher is marked: a piece has none such.
    fn outside(&self, documents: u32) -> Result<bool>;
}
impl Marks for BTreeSet<u32> {
    fn contains(&self, document: u32) -> Result<bool> {
        Ok(BTreeSet::contains(self, &document))
    }
    fn count(&self) -> u64 {
        self.len() as u64
    }
    fn outside(&self, documents: u32) -> Result<bool> {
        Ok(self.last().is_some_and(|id| *id >= documents))
    }
}
/// Dead IDs are supplied per piece; replacement is deletion here plus a live document elsewhere.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub piece: &'a Piece<'a>,
    pub dead: &'a dyn Marks,
}
impl View<'_> {
    /// Before a search: by the count alone, so that no piece's marks are loaded for it.
    pub(crate) fn validate(&self) -> Result<()> {
        if self.dead.count() > u64::from(self.piece.documents) {
            return Err(invalid("more dead documents than the piece holds"));
        }
        Ok(())
    }
    /// Before a merge, which reads every mark of its inputs anyway.
    pub(crate) fn validate_all(&self) -> Result<()> {
        self.validate()?;
        if self.dead.outside(self.piece.documents)? {
            return Err(invalid("dead document outside piece"));
        }
        Ok(())
    }
}
