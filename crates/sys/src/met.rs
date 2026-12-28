//! Whether this thread met an error while it looked at files, also one that nobody passed on.
//! Much of what is read answers "unreadable" with a word or nothing. For an answer that is
//! kept that is not enough: a file somebody else held for a moment would be unreadable for good.
use std::{cell::Cell, io, path::Path};

thread_local! {
    static MET: Cell<u64> = const { Cell::new(0) };
}

/// The same result. An error is counted; that nothing is there is an answer and no error.
pub fn noted<T>(result: io::Result<T>) -> io::Result<T> {
    if let Err(error) = &result
        && error.kind() != io::ErrorKind::NotFound
    {
        MET.set(MET.get().wrapping_add(1));
    }
    result
}

/// Changes with every error this thread meets.
pub fn so_far() -> u64 {
    MET.get()
}

/// What stands in this folder, as far as it can be told. What can't be told is counted.
pub fn entries(folder: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    let found = noted(std::fs::read_dir(folder)).into_iter().flatten();
    found.filter_map(|entry| noted(entry).ok())
}
