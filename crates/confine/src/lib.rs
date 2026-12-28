//! The calls to the system that need `unsafe` (docs/code-rules.md, rule 2): the confined
//! readers and the window's page on Windows, one setting of the memory on Linux.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub mod memory;

/// What a confined reader takes as an argument: protocol words and decimal bounds. No shell and no
/// quoting on Windows, so nothing else is let through there.
pub fn reader_argument(arg: &std::ffi::OsStr) -> bool {
    let bytes = arg.as_encoded_bytes();
    let known = |b: &u8| b.is_ascii_alphanumeric() || b"-=".contains(b);
    !bytes.is_empty() && bytes.iter().all(known)
}

#[cfg(all(windows, feature = "media"))]
pub mod media;
#[cfg(windows)]
mod native;
#[cfg(all(windows, feature = "page"))]
pub mod page;
#[cfg(windows)]
mod reader;
#[cfg(windows)]
pub use reader::*;
