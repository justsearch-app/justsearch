//! S5/S10. Assumption: MemoryDisk::new is checked without env flags; violations panic
//! and report `rule N` (or `RN`), the Disk call, and its filename.
#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]
use jsr_store::{Options, Writer, disk::Disk, memory::MemoryDisk};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};
fn index() -> Arc<MemoryDisk> {
    let d = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(d.clone(), Options::small()).unwrap();
    w.put(b"key", b"value").unwrap();
    w.commit().unwrap();
    drop(w);
    d
}
fn named(d: &MemoryDisk, prefix: &str) -> String {
    d.list()
        .unwrap()
        .into_iter()
        .find(|e| e.name.starts_with(prefix))
        .unwrap()
        .name
}
fn rejected(rule: usize, call: &str, name: &str, f: impl FnOnce()) {
    let outcome = catch_unwind(AssertUnwindSafe(f));
    let panic = outcome.expect_err(
        "planted violation was accepted; rule check is absent or did not fail the test",
    );
    let diagnostic = panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default();
    let lower = diagnostic.to_lowercase();
    assert!(
        lower.contains(&format!("rule {rule}")) || lower.contains(&format!("r{rule}")),
        "missing rule identity: {diagnostic}"
    );
    assert!(lower.contains(call), "missing call: {diagnostic}");
    assert!(diagnostic.contains(name), "missing filename: {diagnostic}");
}
fn list(number: u64) -> Vec<u8> {
    let mut b = b"JSCOM001".to_vec();
    b.extend(2u32.to_le_bytes());
    b.extend(number.to_le_bytes());
    for _ in 0..3 {
        b.extend(0u32.to_le_bytes());
    }
    let checksum = jsr_record::checksum(&b);
    b.extend(checksum);
    b
}
fn stage(d: &MemoryDisk, n: u64) -> String {
    let pin = format!("pin-{n:020}");
    d.create(&pin, b"").unwrap();
    d.flush(&pin).unwrap();
    let staged = format!("commit-{n:020}.new");
    d.create(&staged, &list(n)).unwrap();
    staged
}
fn publish(d: &MemoryDisk, n: u64, save_name: bool) {
    let staged = stage(d, n);
    d.flush(&staged).unwrap();
    d.flush_dir().unwrap();
    d.link(&staged, &format!("commit-{n:020}")).unwrap();
    if save_name {
        d.flush_dir().unwrap();
    }
}
#[test]
fn s5_rule1_reuse_before_and_after_directory_flush() {
    let d = index();
    d.create("scratch", b"").unwrap();
    d.flush("scratch").unwrap();
    d.flush_dir().unwrap();
    d.remove("scratch").unwrap();
    rejected(1, "create", "scratch", || {
        let _ = d.create("scratch", b"new");
    });
    let d = index();
    d.create("scratch", b"").unwrap();
    d.flush("scratch").unwrap();
    d.flush_dir().unwrap();
    d.remove("scratch").unwrap();
    d.flush_dir().unwrap();
    d.create("scratch", b"new").unwrap();
}
#[test]
fn s5_rule2_protected_inode_through_an_alias() {
    let d = index();
    let run = named(&d, "run-");
    d.link(&run, "alias").unwrap();
    rejected(2, "append", "alias", || {
        let _ = d.append("alias", b"bad");
    });
    let d = index();
    d.create("scratch", b"a").unwrap();
    d.append("scratch", b"b").unwrap();
}
#[test]
fn s5_rule3_unflushed_list_and_legal_publication() {
    let d = index();
    let staged = stage(&d, 2);
    d.flush_dir().unwrap();
    let target = format!("commit-{:020}", 2);
    rejected(3, "link", &target, || {
        let _ = d.link(&staged, &target);
    });
    let d = index();
    publish(&d, 2, true);
}
#[test]
fn s5_rule4_remove_referenced_file_and_legal_garbage() {
    let d = index();
    let run = named(&d, "run-");
    rejected(4, "remove", &run, || {
        let _ = d.remove(&run);
    });
    let d = index();
    d.create("scratch", b"").unwrap();
    d.remove("scratch").unwrap();
}
#[test]
fn s5_rule5_latest_list_and_retirement_after_saved_switch() {
    let d = index();
    let commit = named(&d, "commit-");
    rejected(5, "remove", &commit, || {
        let _ = d.remove(&commit);
    });
    let d = index();
    let old = named(&d, "commit-");
    publish(&d, 2, true);
    d.remove(&old).unwrap();
}
#[test]
fn s5_rule6_no_additions_before_marker_name_saved() {
    let d = MemoryDisk::new();
    let hold = d
        .create_held("justsearch-index.new", jsr_record::MARKER)
        .unwrap();
    d.flush("justsearch-index.new").unwrap();
    d.link("justsearch-index.new", "justsearch-index").unwrap();
    rejected(6, "create", "scratch", || {
        let _ = d.create("scratch", b"");
    });
    drop(hold);
    let d = index();
    d.create("scratch", b"").unwrap();
}
#[test]
fn s5_crash_possible_previous_top_is_protected() {
    for rule in [2, 4, 5] {
        let d = index();
        let run = named(&d, "run-");
        let old = named(&d, "commit-");
        publish(&d, 2, false);
        match rule {
            2 => rejected(2, "append", &run, || {
                let _ = d.append(&run, b"bad");
            }),
            4 => rejected(4, "remove", &run, || {
                let _ = d.remove(&run);
            }),
            _ => rejected(5, "remove", &old, || {
                let _ = d.remove(&old);
            }),
        }
    }
}
#[test]
fn s10_undecodable_commit_never_silently_skips_rules() {
    let d = index();
    d.create("bad-list.new", b"undecodable").unwrap();
    d.flush("bad-list.new").unwrap();
    d.flush_dir().unwrap();
    let target = format!("commit-{:020}", 2);
    rejected(3, "link", &target, || {
        let _ = d.link("bad-list.new", &target);
    });
}
#[test]
fn s5_all_six_legal_counterparts_run_even_without_checker() {
    let d = index();
    d.create("scratch", b"a").unwrap();
    d.flush("scratch").unwrap();
    d.flush_dir().unwrap();
    d.remove("scratch").unwrap();
    d.flush_dir().unwrap();
    d.create("scratch", b"b").unwrap(); // R1
    d.append("scratch", b"c").unwrap(); // R2: unreferenced content
    publish(&d, 2, true); // R3: all content and names saved before publication
    d.remove("scratch").unwrap(); // R4: unreferenced file
    d.remove(&format!("commit-{:020}", 1)).unwrap(); // R5: saved new top
    d.create("after-marker", b"legal").unwrap(); // R6
}
#[test]
fn s5_rule3_names_unsaved_and_number_not_increasing() {
    for (n, save_names) in [(2, false), (0, true)] {
        let d = index();
        let source = stage(&d, n);
        d.flush(&source).unwrap();
        if save_names {
            d.flush_dir().unwrap();
        }
        let target = format!("commit-{n:020}");
        rejected(3, "link", &target, || {
            let _ = d.link(&source, &target);
        });
    }
}
