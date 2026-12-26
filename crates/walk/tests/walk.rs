#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_walk::{Bound, Bounds, Event, Walk};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Tree(PathBuf);
impl Tree {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "jsr-walk-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn file(&self, path: impl AsRef<Path>, content: &[u8]) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fn walk(&self, bounds: Bounds) -> Walk {
        Walk::new(
            &self.0,
            OsStr::new("marker"),
            b"ours",
            Bounds {
                marker_read_bytes: 2,
                ..bounds
            },
        )
        .unwrap()
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn key(event: &Event) -> Vec<u8> {
    event
        .parts()
        .iter()
        .flat_map(|p| p.as_encoded_bytes().iter().copied().chain([0]))
        .collect()
}
fn names(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

#[test]
fn w1_files_markers_links_metadata_and_missing_folders() {
    let t = Tree::new();
    t.file("a.txt", b"abc");
    t.file("nested/b.txt", b"hello");
    t.file("excluded/marker", b"ours plus anything");
    t.file("excluded/no.txt", b"no");
    t.file("wrong/marker", b"other");
    t.file("short/marker", b"our");
    t.file("vanishes/x", b"gone");
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        use std::os::unix::fs::symlink;
        t.file(OsString::from_vec(vec![0xff, b'.', b't']), b"bytes");
        symlink(&t.0, t.0.join("cycle")).unwrap();
        symlink(t.0.join("a.txt"), t.0.join("link-file")).unwrap();
        symlink(t.0.join("excluded/marker"), t.0.join("nested/marker")).unwrap();
        symlink("missing", t.0.join("dangling")).unwrap();
    }
    let walk = t.walk(Bounds::default());
    fs::remove_dir_all(t.0.join("vanishes")).unwrap();
    let events: Vec<_> = walk.collect();
    assert!(events.windows(2).all(|w| key(&w[0]) <= key(&w[1])));
    let files: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::File {
                parts,
                size,
                modified,
            } => {
                let metadata =
                    fs::metadata(parts.iter().fold(t.0.clone(), |p, s| p.join(s))).unwrap();
                assert_eq!(*size, metadata.len());
                assert_eq!(*modified, metadata.modified().unwrap());
                Some(parts.clone())
            }
            _ => None,
        })
        .collect();
    assert!(files.contains(&names(&["a.txt"])));
    assert!(files.contains(&names(&["nested", "b.txt"])));
    assert!(files.contains(&names(&["wrong", "marker"])));
    assert!(files.contains(&names(&["short", "marker"])));
    assert_eq!(files.len(), if cfg!(unix) { 5 } else { 4 });
    assert_eq!(
        files
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        files.len()
    );
    #[cfg(unix)]
    assert!(files.iter().any(|p| p[0].as_encoded_bytes()[0] == 0xff));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Excluded { parts } if *parts == names(&["excluded"])))
    );
    assert!(
        events.iter().any(
            |e| matches!(e, Event::Incomplete { parts, .. } if *parts == names(&["vanishes"]))
        )
    );
}

#[test]
fn w1_root_empty_error_and_bounds_are_explicit() {
    let t = Tree::new();
    assert_eq!(t.walk(Bounds::default()).count(), 0);
    assert!(
        Walk::new(
            &t.0.join("absent"),
            OsStr::new("marker"),
            b"ours",
            Bounds::default()
        )
        .is_err()
    );
    t.file("a", b"");
    assert!(
        Walk::new(
            &t.0.join("a"),
            OsStr::new("marker"),
            b"ours",
            Bounds::default()
        )
        .is_err()
    );
    assert!(Walk::new(&t.0, OsStr::new("../marker"), b"ours", Bounds::default()).is_err());
    t.file("dir/f", b"");
    let events: Vec<_> = t
        .walk(Bounds {
            depth: 0,
            ..Bounds::default()
        })
        .collect();
    assert!(events.iter().any(
        |e| matches!(e, Event::Bound { parts, bound: Bound::Depth } if *parts == names(&["dir"]))
    ));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::File { parts, .. } if *parts == names(&["a"])))
    );
    let mut walk = t.walk(Bounds {
        entries: 1,
        ..Bounds::default()
    });
    assert!(walk.any(|e| matches!(
        e,
        Event::Bound {
            bound: Bound::Entries,
            ..
        }
    )));
    assert_eq!(walk.statistics().entries_read, 1);
    let mut walk = t.walk(Bounds {
        entries: 0,
        ..Bounds::default()
    });
    assert!(
        matches!(walk.next(), Some(Event::Bound { parts, bound: Bound::Entries }) if parts.is_empty())
    );
    assert_eq!(walk.next().map(|e| key(&e)), None);
    assert!(
        Walk::new(
            &t.0,
            OsStr::new("marker"),
            b"ours",
            Bounds {
                marker_read_bytes: 0,
                ..Bounds::default()
            }
        )
        .is_err()
    );
    t.file("marker", b"ours");
    assert!(
        matches!(t.walk(Bounds::default()).next(), Some(Event::Excluded { parts }) if parts.is_empty())
    );
}

#[test]
fn w2_byte_order_and_peak_retention_depend_on_width_and_depth() {
    let t = Tree::new();
    for dir in (0..40).rev() {
        for file in (0..30).rev() {
            t.file(format!("d{dir:02}/f{file:02}"), b"x");
        }
    }
    // Prefixes and punctuation distinguish component order from joined slash-byte order.
    t.file("d00-", b"x");
    t.file("d00/z/deeper", b"x");
    let mut walk = t.walk(Bounds::default());
    let events: Vec<_> = walk.by_ref().collect();
    assert_eq!(events.len(), 1202);
    assert!(events.windows(2).all(|w| key(&w[0]) < key(&w[1])));
    let statistics = walk.statistics();
    assert_eq!(statistics.entries_read, 1243);
    assert!(
        statistics.peak_entries_held <= 41 + 31 + 1,
        "{statistics:?}"
    );
    assert!(
        statistics.peak_entries_held < events.len() / 10,
        "{statistics:?}"
    );
}

#[cfg(unix)]
#[test]
fn root_link_is_refused() {
    use std::os::unix::fs::symlink;
    let t = Tree::new();
    symlink(&t.0, t.0.join("link")).unwrap();
    assert!(
        Walk::new(
            &t.0.join("link"),
            OsStr::new("marker"),
            b"ours",
            Bounds::default()
        )
        .is_err()
    );
}

#[test]
fn b1_a_root_holding_the_marker_is_excluded_before_listing() {
    let t = Tree::new();
    t.file("marker", b"ours and more");
    t.file("hidden.txt", b"never listed");
    let events: Vec<_> = t.walk(Bounds::default()).collect();
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0],Event::Excluded { parts } if parts.is_empty()));
}

/// The opening a checked walk takes where nothing binds a reading to a directory: the path
/// must resolve to itself, and the walk resolves it again after listing.
#[cfg(unix)]
fn by_path(_: &jsr_walk::Opened, _: &OsStr, intended: &Path) -> std::io::Result<jsr_walk::Opened> {
    if fs::canonicalize(intended)? != intended {
        return Err(std::io::Error::other("leads elsewhere"));
    }
    Ok(jsr_walk::Opened::Unbound)
}

/// A folder above the root is replaced by a link to a copy while a checked walk goes on: the
/// folders listed afterwards are incomplete, and nothing of the copy is given.
#[cfg(unix)]
#[test]
fn a_folder_reached_through_a_link_put_above_it_is_incomplete() {
    let t = Tree::new();
    t.file("top/root/a.txt", b"a");
    t.file("top/root/sub/b.txt", b"b");
    t.file("copy/root/a.txt", b"a");
    t.file("copy/root/sub/alien.txt", b"alien");
    let root = t.0.join("top/root");
    let checked = || {
        Walk::checked(
            &root,
            OsStr::new("marker"),
            b"ours",
            Bounds::default(),
            jsr_walk::Opened::Unbound,
            by_path,
        )
        .unwrap()
    };
    let mut walk = checked();
    let first = walk.next().unwrap();
    assert_eq!(first.parts(), [OsString::from("a.txt")]);
    fs::rename(t.0.join("top"), t.0.join("top.old")).unwrap();
    std::os::unix::fs::symlink(t.0.join("copy"), t.0.join("top")).unwrap();
    let rest: Vec<_> = walk.collect();
    assert!(
        matches!(rest.as_slice(), [Event::Incomplete { parts, .. }]
            if parts == &[OsString::from("sub")]),
        "{rest:?}"
    );
    // Opened through the link from the start, the root itself is incomplete.
    let events: Vec<_> = checked().collect();
    assert!(
        matches!(events.as_slice(), [Event::Incomplete { parts, .. }] if parts.is_empty()),
        "{events:?}"
    );
    // An unchecked walk is the caller's: it follows the path as given.
    let names: Vec<_> = Walk::new(&root, OsStr::new("marker"), b"ours", Bounds::default())
        .unwrap()
        .map(|e| e.parts().to_vec())
        .collect();
    assert!(names.contains(&vec![OsString::from("sub"), OsString::from("alien.txt")]));
}

/// A relative root, as a caller gives it, is walked as before: nothing compares its spelling.
#[test]
fn a_relative_root_is_walked() {
    let t = Tree::new();
    t.file("x/a.txt", b"a");
    t.file("x/sub/b.txt", b"b");
    let cwd = std::env::current_dir().unwrap();
    let target = t.0.join("x").canonicalize().unwrap();
    let cwd = cwd.canonicalize().unwrap();
    let common = cwd
        .components()
        .zip(target.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut relative = PathBuf::new();
    for _ in common..cwd.components().count() {
        relative.push("..");
    }
    relative.extend(target.components().skip(common));
    assert!(relative.is_relative());
    let names: Vec<_> = Walk::new(&relative, OsStr::new("marker"), b"ours", Bounds::default())
        .unwrap()
        .map(|e| e.parts().to_vec())
        .collect();
    assert_eq!(
        names,
        [
            vec![OsString::from("a.txt")],
            vec![OsString::from("sub"), OsString::from("b.txt")]
        ]
    );
}

/// A drive path without the extended `\\?\` start, as a caller gives it, is walked as before.
#[cfg(windows)]
#[test]
fn a_plain_drive_path_is_walked() {
    let t = Tree::new();
    t.file("a.txt", b"a");
    let root = t.0.clone();
    assert!(!root.as_os_str().to_string_lossy().starts_with(r"\\?\"));
    let events: Vec<_> = Walk::new(&root, OsStr::new("marker"), b"ours", Bounds::default())
        .unwrap()
        .collect();
    assert!(
        matches!(events.as_slice(), [Event::File { parts, .. }] if parts == &[OsString::from("a.txt")])
    );
}
