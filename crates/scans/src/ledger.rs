//! What the index lends the stage. Reading (one content's kept and staged records) is also
//! lent by a read-only index; writing by the index under a run, for
//! one place at a time. The stage never sees the index's writer, rows or word batch.
use crate::StageError;
use std::collections::BTreeMap;

/// The kept and staged records of one content.
pub trait Records {
    type Error;
    /// Their keys: the kept ones in the index's order, then the staged ones not kept.
    fn keys(&self, fingerprint: &[u8]) -> Result<Vec<Vec<u8>>, Self::Error>;
    /// One record's bytes, a staged copy before a kept one; None when there is none.
    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
}

/// How opening the place's file went (operation 8).
pub enum Opened<D> {
    /// Read within the file bound, and unchanged before and after the reading.
    File(D),
    /// No file there, or a link in its place.
    Unavailable,
    /// Its size or time differ from the committed ones before the reading.
    ChangedBefore,
    /// Its size or time differ from the committed ones after the reading.
    ChangedDuring,
    /// It holds more than the file bound.
    OverFileBound,
}

/// The writing operations of one run, for the place the stage is at.
pub trait Ledger: Records {
    /// What the index opens a place's file as.
    type File;
    /// Keep a record (its key is not among the content's records).
    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<(), Self::Error>;
    /// An attempt row as the last commit holds it.
    fn attempts(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
    /// Write an attempt row (a death or a time-out counted).
    fn count(&mut self, key: &[u8], value: &[u8]) -> Result<(), Self::Error>;
    /// Set the place's coverage.
    fn cover(&mut self, coverage: &Coverage) -> Result<(), Self::Error>;
    /// The replacement list was refused too. Keep the text already served.
    fn refused(&mut self, coverage: &Coverage) -> Result<(), Self::Error> {
        self.cover(coverage)
    }
    /// Serve a composition (its key and bytes) for the place, with this coverage.
    fn serve(&mut self, key: &[u8], record: &[u8], coverage: &Coverage) -> Result<(), Self::Error>;
    /// Make the place wait for its reader again.
    fn wait(&mut self) -> Result<(), Self::Error>;
    /// Open the place's file, checked: no link, size and time as committed, before and again
    /// after `read`, the bounded reading (None: over the file bound).
    fn open<D>(
        &mut self,
        read: impl FnOnce(Self::File) -> crate::Result<Option<D>>,
    ) -> Result<Opened<D>, StageError<Self::Error>>;
    /// Is the commit's byte budget reached?
    fn full(&self) -> bool;
    /// Commit what is staged.
    fn commit(&mut self) -> Result<(), Self::Error>;
}

/// A place as the stage sees it.
pub struct Place<'a> {
    pub kind: &'a str,
    /// The reader record's key.
    pub reader: &'a [u8],
    /// The served record's key.
    pub served: Option<&'a [u8]>,
    pub outcome: &'a str,
    pub coverage: &'a Coverage,
}

/// A place's pages by what became of them, with the models asked for and served.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub recognized: u64,
    pub waiting: u64,
    pub failed: u64,
    pub reasons: BTreeMap<String, u64>,
    pub served: BTreeMap<String, u64>,
    pub requested: BTreeMap<String, u64>,
}
