#![allow(clippy::unwrap_used)]
#[path = "../../record/tests/support/lengths.rs"]
mod lengths;
use jsr_store::{Kind, Options, Writer, memory::MemoryDisk};
use std::sync::Arc;

#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);

#[test]
fn a11_record_admission_refuses_every_huge_length_before_allocation() {
    let mut writer = Writer::open(Arc::new(MemoryDisk::new()), Options::small()).unwrap();
    for (field, raw) in lengths::hostile_records() {
        let before = ALLOCATOR.total_allocated();
        let result = writer.add_record(&raw);
        let taken = ALLOCATOR.total_allocated() - before;
        assert_eq!(result.err().map(|e| e.kind), Some(Kind::Damaged), "{field}");
        assert!(taken <= 1024, "huge {field} took {taken} bytes");
        assert_eq!(writer.commit_number(), 0);
        assert!(writer.reader().record_keys(b"").unwrap().is_empty());
    }
}
