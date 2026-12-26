#![allow(clippy::unwrap_used)]
#[path = "support/lengths.rs"]
mod lengths;

#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);

#[test]
fn a11_every_lasting_length_is_refused_before_allocation() {
    for (field, raw) in lengths::hostile_records() {
        let before = ALLOCATOR.total_allocated();
        let result = jsr_record::Record::read(&raw, 4096, None);
        let taken = ALLOCATOR.total_allocated() - before;
        assert!(result.is_err(), "accepted huge {field}");
        assert!(taken <= 1024, "huge {field} took {taken} bytes");
    }
}
