//! What the window gives back of the memory it no longer needs.

/// Blocks from this size on, a large file or picture, go back to the system when they are freed.
/// With 1 MB every search paid for blocks it needs again at once: rows 12 to 44 ms later.
const RETURNED_FROM: libc::c_int = 8 * 1024 * 1024;

/// Keeps glibc from raising that size by itself after the first large block is freed:
/// each thread would then keep the files it read, and a window open for a day grows.
/// Whether the system took it.
#[allow(unsafe_code)]
pub fn return_large_blocks() -> bool {
    // SAFETY: a plain call with two numbers. It reads and writes glibc's own settings under its lock.
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, RETURNED_FROM) == 1 }
}
