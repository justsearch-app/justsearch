use jsr_store::{Kind, disk::Disk, memory::MemoryDisk};
use std::collections::BTreeSet;
type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[test]
fn unsaved_writes_survive_independently_at_original_offsets() -> Result {
    let base = MemoryDisk::new();
    base.fixture().create("file", b"old")?;
    base.fixture().flush("file")?;
    base.fixture().flush_dir()?;
    base.fixture().append("file", b"AB")?;
    base.fixture().append("file", b"CD")?;
    assert_eq!(base.unsaved_changes()?, (0, 2));
    assert_eq!(base.crash_states()?, 9);
    let mut outcomes = BTreeSet::new();
    for (state, expected) in [
        b"old".as_slice(),
        b"oldAB",
        b"oldA",
        b"old\0\0CD",
        b"oldABCD",
        b"oldA\0CD",
        b"old\0\0C",
        b"oldABC",
        b"oldA\0C",
    ]
    .into_iter()
    .enumerate()
    {
        let d = base.fork()?;
        d.crash_state(state)?;
        let actual = d.read("file", 0, d.length("file")? as usize)?;
        assert_eq!(actual, expected, "state {state}");
        outcomes.insert(actual);
        assert_eq!(d.unsaved_changes()?, (0, 0));
        assert_eq!(d.crash_states()?, 1);
    }
    assert_eq!(outcomes.len(), 9);
    Ok(())
}

#[test]
fn unsaved_name_changes_survive_independently_in_issue_order() -> Result {
    let base = MemoryDisk::new();
    base.fixture().create("removed", b"")?;
    base.fixture().flush_dir()?;
    base.fixture().create("created", b"")?;
    base.fixture().link("created", "linked")?;
    base.fixture().remove("removed")?;
    assert_eq!(base.unsaved_changes()?, (3, 2));
    assert_eq!(base.crash_states()?, 72);
    let mut outcomes = BTreeSet::new();
    for state in 0..base.crash_states()? {
        let d = base.fork()?;
        d.crash_state(state)?;
        let names: BTreeSet<_> = d.list()?.into_iter().map(|e| e.name).collect();
        let actual = (
            names.contains("created"),
            names.contains("linked"),
            !names.contains("removed"),
        );
        assert_eq!(actual, (state & 1 != 0, state & 2 != 0, state & 4 != 0));
        outcomes.insert(actual);
    }
    assert_eq!(outcomes.len(), 8);
    let d = MemoryDisk::new();
    d.fixture().create("transient", b"")?;
    d.fixture().remove("transient")?;
    assert_eq!(d.crash_states()?, 12);
    for state in 0..d.crash_states()? {
        let copy = d.fork()?;
        copy.crash_state(state)?;
        assert_eq!(!copy.list()?.is_empty(), state & 3 == 1);
    }
    Ok(())
}

#[test]
fn names_and_writes_have_independent_digits_and_flushes_persist() -> Result {
    let base = MemoryDisk::new();
    base.fixture().create("saved", b"old")?;
    base.fixture().flush("saved")?;
    base.fixture().flush_dir()?;
    base.fixture().append("saved", b"abcdefgh")?;
    base.fixture().create("new", b"new!")?;
    assert_eq!(base.unsaved_changes()?, (1, 2));
    assert_eq!(base.crash_states()?, 18);
    for state in 0..base.crash_states()? {
        let d = base.fork()?;
        d.crash_state(state)?;
        assert_eq!(
            d.read("saved", 0, d.length("saved")? as usize)?,
            [b"old".as_slice(), b"oldabcdefgh", b"oldabcd"][(state / 2) % 3]
        );
        assert_eq!(d.list()?.iter().any(|e| e.name == "new"), state % 2 == 1);
        if state % 2 == 1 {
            assert_eq!(
                d.read("new", 0, d.length("new")? as usize)?,
                [b"".as_slice(), b"new!", b"ne"][state / 6]
            );
        }
    }
    assert_eq!(
        base.crash_state(18).err().map(|e| e.kind),
        Some(Kind::Usage)
    );
    assert_eq!(base.unsaved_changes()?, (1, 2));
    assert_eq!(base.read("saved", 0, 11)?, b"oldabcdefgh");
    base.fixture().flush("saved")?;
    base.fixture().flush("new")?;
    base.fixture().flush_dir()?;
    assert_eq!(base.crash_states()?, 1);
    base.crash_state(0)?;
    assert_eq!(base.read("saved", 0, 11)?, b"oldabcdefgh");
    assert_eq!(base.read("new", 0, 4)?, b"new!");
    Ok(())
}
