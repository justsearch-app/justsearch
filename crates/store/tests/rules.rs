//! Clause coverage for the default single-call checker and its isolated fixture interface.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_store::{
    Options, Reader, Writer,
    disk::Disk,
    memory::{Fault, MemoryDisk},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};
const MARKER: &str = "justsearch-index";
fn commit(n: u64) -> String {
    format!("commit-{n:020}")
}
fn pin(n: u64) -> String {
    format!("pin-{n:020}")
}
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
fn bytes(d: &MemoryDisk, name: &str) -> Vec<u8> {
    d.read(name, 0, d.length(name).unwrap() as usize).unwrap()
}
fn reject(rule: usize, call: &str, name: &str, f: impl FnOnce()) {
    let p = catch_unwind(AssertUnwindSafe(f)).expect_err("violation accepted");
    let msg = p
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| p.downcast_ref::<&str>().copied())
        .unwrap();
    assert!(
        msg.contains(&format!("rule {rule}")) && msg.contains(call) && msg.contains(name),
        "{msg}"
    );
}
fn list(n: u64) -> Vec<u8> {
    let mut b = b"JSCOM001".to_vec();
    b.extend(2u32.to_le_bytes());
    b.extend(n.to_le_bytes());
    b.extend([0; 12]);
    b.extend(jsr_record::checksum(&b));
    b
}
fn stage(d: &MemoryDisk, n: u64, b: &[u8]) {
    d.create(&pin(n), b"").unwrap();
    d.flush(&pin(n)).unwrap();
    d.create("staged", b).unwrap();
    d.flush("staged").unwrap();
    d.flush_dir().unwrap();
}
fn publish(d: &MemoryDisk, n: u64, save: bool) {
    let source = format!("stage-{n}");
    d.create(&pin(n), b"").unwrap();
    d.flush(&pin(n)).unwrap();
    d.create(&source, &list(n)).unwrap();
    d.flush(&source).unwrap();
    d.flush_dir().unwrap();
    d.link(&source, &commit(n)).unwrap();
    if save {
        d.flush_dir().unwrap();
    }
}
#[test]
fn transient_name_reuse_by_link_needs_a_directory_flush() {
    for saved in [false, true] {
        let d = index();
        d.create("scratch", b"x").unwrap();
        if saved {
            d.flush_dir().unwrap();
        }
        d.remove("scratch").unwrap();
        reject(1, "link", "scratch", || {
            let _ = d.link(MARKER, "scratch");
        });
    }
    let d = index();
    d.create("scratch", b"").unwrap();
    d.remove("scratch").unwrap();
    d.flush_dir().unwrap();
    d.link(MARKER, "scratch").unwrap();
}
#[test]
fn list_inode_and_crash_possible_old_dependency_binding_are_immutable() {
    let d = index();
    d.link(&commit(1), "alias").unwrap();
    reject(2, "append", "alias", || {
        let _ = d.append("alias", b"x");
    });
    let d = index();
    let run = named(&d, "run-");
    d.link(&run, "old-inode").unwrap();
    // Impossible under checked calls, but isolates an old crash-possible binding.
    d.fixture().remove(&run).unwrap();
    d.fixture().create(&run, b"replacement").unwrap();
    reject(2, "append", "old-inode", || {
        let _ = d.append("old-inode", b"x");
    });
}
#[test]
fn publication_checks_each_dependency_clause_and_final_creates() {
    for variant in ["dirty", "unsaved", "missing-pin", "marker", "higher-saved"] {
        let d = index();
        let run = named(&d, "run-");
        let mut b = bytes(&d, &commit(1));
        b[12..20].copy_from_slice(&2u64.to_le_bytes());
        let end = b.len() - 32;
        let checksum = jsr_record::checksum(&b[..end]);
        b[end..].copy_from_slice(&checksum);
        stage(&d, 2, &b);
        match variant {
            "dirty" => d.fixture().append(&run, b"x").unwrap(),
            "unsaved" => {
                let content = bytes(&d, &run);
                d.fixture().remove(&run).unwrap();
                d.fixture().create(&run, &content).unwrap();
                d.fixture().flush(&run).unwrap();
            }
            "missing-pin" => d.fixture().remove(&pin(2)).unwrap(),
            "marker" => {
                d.fixture().link(MARKER, "marker-alias").unwrap();
                d.fixture().remove(MARKER).unwrap();
                d.fixture().link("marker-alias", MARKER).unwrap();
            }
            _ => {
                publish(&d, 3, true);
                d.fixture().remove(&commit(3)).unwrap();
            }
        }
        reject(3, "link", &commit(2), || {
            let _ = d.link("staged", &commit(2));
        });
    }
    for held in [false, true] {
        let d = index();
        let name = commit(2);
        reject(
            3,
            if held { "create_held" } else { "create" },
            &name,
            || {
                if held {
                    let _ = d.create_held(&name, &list(2));
                } else {
                    let _ = d.create(&name, &list(2));
                }
            },
        );
    }
    let d = index();
    stage(&d, 2, &list(2));
    d.link("staged", &commit(2)).unwrap();
}
#[test]
fn several_optional_highest_lists_keep_every_possible_top() {
    for rule in [4, 5] {
        for n in 1..=3 {
            let d = index();
            publish(&d, 2, false);
            // A third independently optional list, without saving list 2's name.
            d.fixture().create(&pin(3), b"").unwrap();
            d.fixture().flush(&pin(3)).unwrap();
            d.fixture().create("third", &list(3)).unwrap();
            d.fixture().flush("third").unwrap();
            d.fixture().link("third", &commit(3)).unwrap();
            let name = if rule == 4 { pin(n) } else { commit(n) };
            reject(rule, "remove", &name, || {
                let _ = d.remove(&name);
            });
        }
    }
    let d = index();
    publish(&d, 2, true);
    let old_run = named(&d, "run-");
    d.remove(&commit(1)).unwrap();
    d.flush_dir().unwrap();
    d.remove(&old_run).unwrap();
}
#[test]
fn marker_content_removal_and_alias_mutation() {
    let d = MemoryDisk::new();
    d.create("justsearch-index.new", jsr_record::MARKER)
        .unwrap();
    reject(6, "link", MARKER, || {
        let _ = d.link("justsearch-index.new", MARKER);
    });
    let d = index();
    reject(6, "remove", MARKER, || {
        let _ = d.remove(MARKER);
    });
    let d = index();
    d.link(MARKER, "alias").unwrap();
    reject(6, "append", "alias", || {
        let _ = d.append("alias", b"x");
    });
    let d = Arc::new(MemoryDisk::new());
    assert_eq!(
        Reader::open(d.clone(), Options::small())
            .unwrap()
            .commit_number(),
        0
    );
    d.create_held("justsearch-index.new", &jsr_record::MARKER[..3])
        .unwrap();
    assert_eq!(
        Reader::open(d.clone(), Options::small())
            .unwrap()
            .commit_number(),
        0
    );
    drop(Writer::open(d, Options::small()).unwrap());
}
#[test]
fn failed_partial_mutations_are_checked_but_stopped_calls_do_nothing() {
    for fault in [Fault::Write, Fault::Full] {
        let d = index();
        d.create("scratch", b"").unwrap();
        d.remove("scratch").unwrap();
        d.arm(0, fault).unwrap();
        reject(1, "create", "scratch", || {
            let _ = d.create("scratch", b"partial");
        });
        let d = index();
        let run = named(&d, "run-");
        d.arm(0, fault).unwrap();
        reject(2, "append", &run, || {
            let _ = d.append(&run, b"partial");
        });
    }
    let d = index();
    let run = named(&d, "run-");
    let before = bytes(&d, &run);
    d.arm(0, Fault::Stop).unwrap();
    assert!(d.append(&run, b"illegal if written").is_err());
    assert_eq!(bytes(&d.fork().unwrap(), &run), before);
    let d = index();
    d.create("scratch", b"").unwrap();
    d.remove("scratch").unwrap();
    d.arm(0, Fault::Flush).unwrap();
    assert!(d.flush_dir().is_err());
    let fork = d.fork().unwrap();
    reject(1, "create", "scratch", || {
        let _ = fork.create("scratch", b"");
    });
    let d = index();
    d.create("staged", &list(2)).unwrap();
    d.arm(0, Fault::Flush).unwrap();
    assert!(d.flush("staged").is_err());
    reject(3, "link", &commit(2), || {
        let _ = d.link("staged", &commit(2));
    });
}
#[test]
fn undecodable_top_fails_every_changing_entry_even_with_a_valid_optional_top() {
    for call in [
        "prepare",
        "flush",
        "flush_dir",
        "create",
        "create_held",
        "append",
        "link",
        "remove",
    ] {
        for damage in ["old-form", "count", "checksum"] {
            let d = index();
            publish(&d, 2, false);
            let mut b = bytes(&d, &commit(1));
            if damage == "old-form" {
                b[8..12].copy_from_slice(&1u32.to_le_bytes());
            }
            if damage == "count" {
                b[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
            }
            let end = b.len() - 32;
            let checksum = jsr_record::checksum(&b[..end]);
            b[end..].copy_from_slice(&checksum);
            if damage == "checksum" {
                b[end] ^= 1;
            }
            d.fixture().replace_bytes(&commit(1), b).unwrap();
            let name = match call {
                "prepare" | "flush_dir" => ".",
                "flush" | "append" | "remove" => "stage-2",
                _ => "scratch",
            };
            reject(3, call, name, || match call {
                "prepare" => {
                    let _ = d.prepare();
                }
                "flush" => {
                    let _ = d.flush(name);
                }
                "flush_dir" => {
                    let _ = d.flush_dir();
                }
                "create" => {
                    let _ = d.create(name, b"");
                }
                "create_held" => {
                    let _ = d.create_held(name, b"");
                }
                "append" => {
                    let _ = d.append(name, b"x");
                }
                "link" => {
                    let _ = d.link(MARKER, name);
                }
                _ => {
                    let _ = d.remove(name);
                }
            });
        }
    }
}
#[test]
fn fixtures_are_explicit_do_not_leak_and_preserve_model_state() {
    let d = MemoryDisk::new();
    let raw = d.fixture();
    raw.create("scratch", b"old").unwrap();
    raw.flush("scratch").unwrap();
    raw.flush_dir().unwrap();
    raw.remove("scratch").unwrap();
    raw.create("scratch", b"new").unwrap();
    raw.append("scratch", b"er").unwrap();
    let trace = d.trace().unwrap();
    let changes = d.unsaved_changes().unwrap();
    let stats = d.stats().unwrap();
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _fixture = d.fixture();
        panic!("fixture setup failed");
    }));
    assert_eq!(d.trace().unwrap(), trace);
    assert_eq!(d.unsaved_changes().unwrap(), changes);
    assert_eq!(d.stats().unwrap(), stats);
    // Raw setup never changes the checked handle, including after a panic.
    reject(6, "create", "other", || {
        let _ = d.create("other", b"");
    });
    let d = index();
    let raw = d.fixture();
    raw.create("scratch", b"").unwrap();
    raw.remove("scratch").unwrap();
    // An already-held raw handle cannot exempt store operations.
    let mut w = Writer::open(d.clone(), Options::small()).unwrap();
    w.put(b"other", b"value").unwrap();
    w.commit().unwrap();
    drop(w);
    let run = named(&d, "run-");
    reject(2, "append", &run, || {
        let _ = d.append(&run, b"x");
    });
}

#[test]
fn format_file_count_ceiling_is_independent_of_default_opening_bounds() {
    let d = index();
    // Just over the default 65,536 bound, with real empty dependency inodes.
    let count = Options::default().max_files + 1;
    let mut b = b"JSCOM001".to_vec();
    b.extend(2u32.to_le_bytes());
    b.extend(2u64.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend((count as u32).to_le_bytes());
    for i in 0..count {
        let n = format!("rec-fixture-{i}");
        d.fixture().create(&n, jsr_record::FILE_HEADER).unwrap();
        d.fixture().flush(&n).unwrap();
        b.extend((n.len() as u32).to_le_bytes());
        b.extend(n.as_bytes());
        b.extend(8u64.to_le_bytes());
        b.extend(0u64.to_le_bytes());
    }
    b.extend(0u32.to_le_bytes());
    b.extend(jsr_record::checksum(&b));
    d.fixture().flush_dir().unwrap();
    stage(&d, 2, &b);
    d.link("staged", &commit(2)).unwrap();
    d.flush_dir().unwrap();
    let options = Options {
        max_files: count,
        max_manifest_bytes: b.len(),
        ..Options::default()
    };
    Reader::open(d.clone(), options).unwrap().check().unwrap();
}

#[test]
fn first_creation_name_reuse_accepts_only_marker_prefix_versions() {
    const NEW: &str = "justsearch-index.new";
    for call in ["create", "create_held", "link"] {
        for saved in [false, true] {
            for length in 0..=jsr_record::MARKER.len() {
                let d = MemoryDisk::new();
                d.create(NEW, &jsr_record::MARKER[..length]).unwrap();
                if saved {
                    d.flush(NEW).unwrap();
                    d.flush_dir().unwrap();
                }
                d.remove(NEW).unwrap();
                match call {
                    "create" => d.create(NEW, jsr_record::MARKER).unwrap(),
                    "create_held" => drop(d.create_held(NEW, &jsr_record::MARKER[..3]).unwrap()),
                    _ => {
                        // The source is another inode; only the destination is exempt.
                        d.fixture().create("source", jsr_record::MARKER).unwrap();
                        d.link("source", NEW).unwrap();
                    }
                }
            }
        }
        for bad in [
            "replacement",
            "old-saved",
            "old-unsaved",
            "lost-earlier-write",
        ] {
            let d = MemoryDisk::new();
            if bad == "old-saved" {
                d.fixture().create(NEW, b"wrong").unwrap();
                d.fixture().flush(NEW).unwrap();
                d.fixture().flush_dir().unwrap();
                d.fixture()
                    .replace_bytes(NEW, jsr_record::MARKER.to_vec())
                    .unwrap();
            } else if bad == "lost-earlier-write" {
                d.create(NEW, &jsr_record::MARKER[..3]).unwrap();
                d.append(NEW, &jsr_record::MARKER[3..]).unwrap();
            } else {
                let old = if bad == "old-unsaved" {
                    &b"wrong"[..]
                } else {
                    jsr_record::MARKER
                };
                d.create(NEW, old).unwrap();
                if bad == "old-unsaved" {
                    d.fixture()
                        .replace_bytes(NEW, jsr_record::MARKER.to_vec())
                        .unwrap();
                }
            }
            d.remove(NEW).unwrap();
            let replacement = if bad == "replacement" {
                &b"wrong"[..]
            } else {
                jsr_record::MARKER
            };
            if call == "link" {
                d.fixture().create("source", replacement).unwrap();
            }
            reject(1, call, NEW, || match call {
                "create" => {
                    let _ = d.create(NEW, replacement);
                }
                "create_held" => {
                    let _ = d.create_held(NEW, replacement);
                }
                _ => {
                    let _ = d.link("source", NEW);
                }
            });
        }
    }
}
