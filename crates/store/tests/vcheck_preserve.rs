//! S8/S11: disk-model and real-folder preservation checks using temporary resources only.
#![allow(clippy::unwrap_used, clippy::panic)]
use jsr_store::{
    Kind, Options, Writer,
    disk::Disk,
    memory::{Fault, MemoryDisk},
};
use jsr_store::{Reader, disk::RealDisk};
use std::{collections::BTreeMap, sync::Arc};
fn model() -> MemoryDisk {
    let d = Arc::new(MemoryDisk::new());
    drop(Writer::open(d.clone(), Options::small()).unwrap());
    d.fork().unwrap()
}
fn image(d: &dyn Disk) -> BTreeMap<String, Vec<u8>> {
    d.list()
        .unwrap()
        .into_iter()
        .map(|e| {
            let bytes = d.read(&e.name, 0, e.length as usize).unwrap();
            (e.name, bytes)
        })
        .collect()
}
#[test]
fn s8_stops_do_not_change_content_names_or_durability() {
    type Op = fn(&MemoryDisk) -> jsr_store::Result<()>;
    let calls: [(&str, Op); 8] = [
        ("prepare", |d| d.prepare()),
        ("create", |d| d.create("new", b"abcdef")),
        ("create-held", |d| d.create_held("new", b"abcdef").map(drop)),
        ("append", |d| d.append("scratch", b"abcdef")),
        ("link", |d| d.link("scratch", "new")),
        ("remove", |d| d.remove("scratch")),
        ("flush", |d| d.flush("scratch")),
        ("flush-dir", |d| d.flush_dir()),
    ];
    for (name, op) in calls {
        let d = model();
        d.create("scratch", b"old").unwrap();
        d.flush("scratch").unwrap();
        d.flush_dir().unwrap();
        d.append("scratch", b"unsaved").unwrap();
        let before = image(&d);
        let unsaved = d.unsaved_changes().unwrap();
        let states = d.crash_states().unwrap();
        d.arm(0, Fault::Stop).unwrap();
        assert_eq!(op(&d).err().map(|e| e.kind), Some(Kind::Io), "{name}");
        assert_eq!(d.trace().unwrap().len(), 1, "{name}");
        assert_eq!(d.unsaved_changes().unwrap(), unsaved, "{name}");
        assert_eq!(d.crash_states().unwrap(), states);
        assert_eq!(image(&d.fork().unwrap()), before);
    }
}
#[test]
fn s8_failed_writes_partial_failed_flushes_unsaved_trace_errors() {
    for fault in [Fault::Write, Fault::Full] {
        let d = model();
        d.arm(0, fault).unwrap();
        let kind = if fault == Fault::Full {
            Kind::Full
        } else {
            Kind::Io
        };
        assert_eq!(
            d.create("scratch", b"abcdef").err().map(|e| e.kind),
            Some(kind)
        );
        assert_eq!(d.trace().unwrap(), vec!["create"]);
        assert_eq!(d.read("scratch", 0, 3).unwrap(), b"abc");
        d.arm(0, fault).unwrap();
        assert_eq!(
            d.append("scratch", b"uvwxyz").err().map(|e| e.kind),
            Some(kind)
        );
        assert_eq!(d.trace().unwrap(), vec!["append"]);
        assert_eq!(d.read("scratch", 0, 6).unwrap(), b"abcuvw");
    }
    let d = model();
    d.create("scratch", b"old").unwrap();
    d.flush("scratch").unwrap();
    d.flush_dir().unwrap();
    d.append("scratch", b"new").unwrap();
    d.arm(0, Fault::Flush).unwrap();
    assert_eq!(d.flush("scratch").err().map(|e| e.kind), Some(Kind::Io));
    assert_eq!(d.trace().unwrap(), vec!["flush"]);
    d.crash_state(0).unwrap();
    assert_eq!(d.read("scratch", 0, 3).unwrap(), b"old");
    let d = model();
    d.create("new", b"bytes").unwrap();
    d.flush("new").unwrap();
    d.arm(0, Fault::Flush).unwrap();
    assert_eq!(d.flush_dir().err().map(|e| e.kind), Some(Kind::Io));
    d.crash_state(0).unwrap();
    assert_eq!(d.length("new").err().map(|e| e.kind), Some(Kind::Gone));
}
#[test]
fn s8_held_creation_fork_unsaved_state_and_largest_read() {
    let d = model();
    let hold = d.create_held("scratch", b"abcdef").unwrap();
    assert_eq!(
        d.lock("scratch", false).err().map(|e| e.kind),
        Some(Kind::Locked)
    );
    let fork = d.fork().unwrap();
    assert_eq!(
        fork.unsaved_changes().unwrap(),
        d.unsaved_changes().unwrap()
    );
    assert_eq!(fork.read("scratch", 0, 6).unwrap(), b"abcdef");
    drop(fork.lock("scratch", false).unwrap().unwrap());
    let old = d.stats().unwrap();
    d.read("scratch", 0, 5).unwrap();
    d.read("scratch", 0, 2).unwrap();
    assert_eq!(d.stats().unwrap().largest_read, 5);
    assert_eq!((d.stats().unwrap() - old).largest_read, 5);
    assert_eq!(
        d.create("scratch", b"no").err().map(|e| e.kind),
        Some(Kind::Io)
    );
    drop(hold);
    drop(d.lock("scratch", false).unwrap().unwrap());
}
#[test]
fn s11_reader_admission_unchanged_real_folder() {
    #[cfg(unix)]
    use std::os::unix::fs::symlink as link;
    use std::{fs, path::Path};
    /// Windows: a junction, which the ordinary user may make (a symbolic link needs Developer
    /// Mode), dangling as the Unix link is.
    #[cfg(windows)]
    fn link(target: &str, name: std::path::PathBuf) -> std::io::Result<()> {
        let status = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(&name)
            .arg(name.with_file_name(target))
            .stdout(std::process::Stdio::null())
            .status()?;
        assert!(status.success(), "junction not made: {status}");
        Ok(())
    }
    fn snapshot(root: &Path) -> BTreeMap<String, (u64, String, Vec<u8>)> {
        fs::read_dir(root)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                let m = fs::symlink_metadata(&p).unwrap();
                let kind = if m.is_symlink() {
                    format!("link:{}", fs::read_link(&p).unwrap().display())
                } else if m.is_dir() {
                    "dir".into()
                } else {
                    "file".into()
                };
                let bytes = if m.is_file() {
                    read_unless_locked(&p).unwrap()
                } else {
                    vec![]
                };
                (
                    p.file_name().unwrap().to_str().unwrap().to_owned(),
                    (m.len(), kind, bytes),
                )
            })
            .collect()
    }
    let root = std::env::temp_dir().join(format!("vcheck-admission-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let outcome = std::panic::catch_unwind(|| {
        // Every valid unfinished prefix, plus empty folder, foreign content and both nonregular forms.
        for variant in 0..jsr_record::MARKER.len() + 7 {
            let p = root.join(variant.to_string());
            fs::create_dir(&p).unwrap();
            let valid = variant <= jsr_record::MARKER.len() + 1;
            if (1..=jsr_record::MARKER.len() + 1).contains(&variant) {
                fs::write(
                    p.join("justsearch-index.new"),
                    &jsr_record::MARKER[..variant - 1],
                )
                .unwrap();
            } else if variant == jsr_record::MARKER.len() + 2 {
                fs::write(p.join("foreign"), b"foreign").unwrap();
            } else if variant == jsr_record::MARKER.len() + 3 {
                fs::write(p.join("justsearch-index"), b"invalid").unwrap();
            } else if variant == jsr_record::MARKER.len() + 4 {
                fs::create_dir(p.join("justsearch-index.new")).unwrap();
            } else if variant == jsr_record::MARKER.len() + 5 {
                link("missing-target", p.join("justsearch-index.new")).unwrap();
            } else if variant == jsr_record::MARKER.len() + 6 {
                fs::write(p.join("justsearch-index.new"), b"bad").unwrap();
            }
            let before = snapshot(&p);
            let disk = Arc::new(RealDisk::new(&p));
            let result = Reader::open(disk.clone(), Options::small());
            if valid {
                assert!(
                    result.is_ok(),
                    "valid unfinished variant={variant}: {:?}",
                    result.err()
                );
            } else {
                assert_eq!(
                    result.err().map(|e| e.kind),
                    Some(Kind::Refused),
                    "variant={variant}"
                );
            }
            assert_eq!(snapshot(&p), before, "reader variant={variant}");
            if !valid {
                assert_eq!(
                    Writer::open(disk, Options::small()).err().map(|e| e.kind),
                    Some(Kind::Refused)
                );
                assert_eq!(snapshot(&p), before);
            }
        }
    });
    fs::remove_dir_all(&root).unwrap();
    if let Err(e) = outcome {
        std::panic::resume_unwind(e);
    }
}
/// On Windows a file another process has locked cannot be read (error 33); the store never
/// reads its lock files, so such a file is compared by its length only.
fn read_unless_locked(p: &std::path::Path) -> std::io::Result<Vec<u8>> {
    match std::fs::read(p) {
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(33) => {
            Ok(format!("locked, {} bytes", std::fs::metadata(p)?.len()).into_bytes())
        }
        r => r,
    }
}
