//! Immutable runs, records, and pieces switched by a durable commit list. See README.md.
mod codec;
pub mod disk;
mod error;
mod folder;
mod manifest;
pub mod memory;
mod piece;
mod reader;
mod run;
mod writer;
pub use error::{Error, Kind, Result};
pub use folder::MARKER as MARKER_NAME;
pub use folder::{SEARCH_FORM, marker_form};
pub use jsr_record::MARKER as MARKER_BYTES;
pub use manifest::FORM as COMMIT_FORM;
pub use reader::{Reader, ReaderId};
pub use run::FORM as RUN_FORM;
pub use writer::{Upkeep, Writer};

pub const NEWER_DATA: &str = "A newer version's data is here. This program is older.";

// Inclusive ceilings of opening options; the narrower ones follow the u32 forms.
const BYTE_CEILING: u64 = 1 << 48;
const ITEM_CEILING: u64 = (1 << 32) - 2;
const COUNT_CEILING: u64 = 1 << 32;
const FILE_COUNT_CEILING: u64 = (1 << 32) - 1;

/// Size limits are guesses, supplied by the caller; see README for defaults.
#[derive(Clone, Debug)]
pub struct Options {
    pub block_bytes: usize,
    /// Keep top-level key families in separate blocks and merged files.
    pub separate_key_prefixes: bool,
    pub run_fanout: usize,
    /// How many files level 0 holds before a merge is due.
    pub level0_files: usize,
    pub table_file_bytes: u64,
    pub cache_bytes: u64,
    pub record_file_bytes: usize,
    pub rewrite_dead_bytes: u64,
    /// How many small record files a commit holds before upkeep joins some.
    pub join_files: usize,
    pub upkeep_bytes: u64,
    pub max_item_bytes: usize,
    pub max_file_bytes: u64,
    pub max_manifest_bytes: usize,
    pub max_index_bytes: usize,
    pub max_files: usize,
    pub open_attempts: usize,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            block_bytes: 16 * 1024,
            separate_key_prefixes: false,
            run_fanout: 4,
            level0_files: 4,
            table_file_bytes: 4 * 1024 * 1024,
            cache_bytes: 32 * 1024 * 1024,
            record_file_bytes: 4 * 1024 * 1024,
            rewrite_dead_bytes: 1024 * 1024,
            join_files: 1024,
            upkeep_bytes: 128 * 1024 * 1024,
            max_item_bytes: 64 * 1024 * 1024,
            max_file_bytes: 16 * 1024 * 1024 * 1024,
            max_manifest_bytes: 16 * 1024 * 1024,
            max_index_bytes: 64 * 1024 * 1024,
            max_files: 65536,
            open_attempts: 32,
        }
    }
}
impl Options {
    pub fn small() -> Self {
        Self {
            block_bytes: 256,
            separate_key_prefixes: false,
            run_fanout: 3,
            level0_files: 3,
            table_file_bytes: 1024,
            cache_bytes: 4096,
            record_file_bytes: 1024,
            rewrite_dead_bytes: 1,
            join_files: 1024,
            upkeep_bytes: 2 * 1024 * 1024,
            max_item_bytes: 1024 * 1024,
            max_file_bytes: 16 * 1024 * 1024,
            max_manifest_bytes: 1024 * 1024,
            max_index_bytes: 1024 * 1024,
            max_files: 4096,
            open_attempts: 32,
        }
    }
    pub(crate) fn validate(&self) -> Result<()> {
        if self.block_bytes as u64 > ITEM_CEILING
            || self.max_item_bytes as u64 > ITEM_CEILING
            || self.record_file_bytes as u64 > BYTE_CEILING
            || self.rewrite_dead_bytes > BYTE_CEILING
            || self.upkeep_bytes > BYTE_CEILING
            || self.table_file_bytes > BYTE_CEILING
            || self.cache_bytes > BYTE_CEILING
            || self.table_file_bytes < 64
            || self.table_file_bytes > self.max_file_bytes
            || self.max_file_bytes > BYTE_CEILING
            || self.max_manifest_bytes as u64 > BYTE_CEILING
            || self.max_index_bytes as u64 > BYTE_CEILING
            || self.run_fanout as u64 > COUNT_CEILING
            || self.level0_files as u64 > COUNT_CEILING
            || self.level0_files == 0
            || self.join_files < 2
            || self.max_files as u64 > FILE_COUNT_CEILING
            || self.open_attempts as u64 > COUNT_CEILING
            || self.max_file_bytes == 0
            || self.max_manifest_bytes == 0
            || self.max_index_bytes == 0
            || self.block_bytes < 64
            || self.block_bytes > self.max_item_bytes
            || self.run_fanout < 2
            || self.record_file_bytes < 8
            || self.record_file_bytes > self.max_file_bytes as usize
            || self.record_file_bytes as u64 > self.upkeep_bytes
            || self.max_item_bytes < 256
            || self.max_files == 0
            || self.open_attempts == 0
            || self.upkeep_bytes == 0
        {
            return Err(Error::usage("invalid store limits"));
        }
        Ok(())
    }
    /// The target of a level from 1 on, in bytes of its files; saturating.
    pub(crate) fn level_target(&self, level: u32) -> u64 {
        let mut target = self.table_file_bytes;
        for _ in 0..level {
            target = target.saturating_mul(self.run_fanout as u64);
        }
        target
    }
    pub(crate) fn max_block_bytes(&self) -> usize {
        self.block_bytes
            .saturating_add(self.max_item_bytes.saturating_mul(2))
            .saturating_add(64)
    }
    /// Planted: a file is not ended before a bound of its form, and nothing is refused where it
    /// is staged for being too long to stand in a file.
    pub(crate) fn plant_index_unbounded(&self) -> bool {
        Plant::open().is("index-bound-not-kept")
    }
    pub(crate) fn item(&self, b: &[u8]) -> Result<()> {
        self.item_len(b.len())
    }
    pub(crate) fn item_len(&self, len: usize) -> Result<()> {
        if len >= self.max_item_bytes {
            return Err(Error::usage("item exceeds bound"));
        }
        Ok(())
    }
}
#[derive(Clone, Default)]
pub(crate) struct Plant {
    #[cfg(feature = "planted")]
    name: Option<String>,
}
impl Plant {
    fn open() -> Self {
        Self {
            #[cfg(feature = "planted")]
            name: std::env::var("JSR_PLANT").ok(),
        }
    }
    pub(crate) fn is(&self, name: &str) -> bool {
        #[cfg(feature = "planted")]
        {
            self.name.as_deref() == Some(name)
        }
        #[cfg(not(feature = "planted"))]
        {
            let _ = name;
            false
        }
    }
}
