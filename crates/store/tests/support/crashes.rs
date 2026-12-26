use jsr_store::{Error, Kind, Result, memory::MemoryDisk};
use std::ops::Range;

pub fn states(disk: &MemoryDisk, stop: &str) -> Result<Range<usize>> {
    let (names, writes) = disk.unsaved_changes()?;
    let count = disk.crash_states().map_err(|e| {
        Error::new(
            Kind::Usage,
            format!("{stop}: {names} unsaved name changes, {writes} unsaved writes: {e}"),
        )
    })?;
    assert!(
        count <= 4096,
        "{stop}: {names} unsaved name changes, {writes} unsaved writes: {count} states exceeds 4096"
    );
    Ok(0..count)
}
