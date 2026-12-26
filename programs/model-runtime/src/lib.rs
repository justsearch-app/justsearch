//! Checked model snapshots and a CPU executor shared by the standalone runners.
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod native;

pub use native::{Array, FloatOutput, Model, Runtime, input_closed};

use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

pub const MAX_MODEL_BYTES: usize = 512_000_000;

pub fn checked_bytes(
    path: &Path,
    expected: &str,
    limit: usize,
) -> Result<(Vec<u8>, [u8; 32]), String> {
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{}: invalid SHA-256", path.display()));
    }
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    if bytes.len() > limit {
        return Err(format!("{} exceeds {limit} bytes", path.display()));
    }
    let digest = Sha256::digest(&bytes);
    if !format!("{digest:x}").eq_ignore_ascii_case(expected) {
        return Err(format!(
            "{}: SHA-256 mismatch (expected {expected}, got {digest:x})",
            path.display()
        ));
    }
    Ok((bytes, digest.into()))
}

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn library_hash(path: &Path) -> Result<[u8; 32], String> {
    let read = || -> io::Result<[u8; 32]> {
        let mut file = File::open(path)?;
        let mut hash = Sha256::new();
        io::copy(&mut file, &mut hash)?;
        Ok(hash.finalize().into())
    };
    read().map_err(|e| format!("hashing runtime {}: {e}", path.display()))
}
