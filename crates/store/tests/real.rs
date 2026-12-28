//! The store on real files: no link in the index folder is followed, also when one is put in
//! a file's place at the moment of opening (C12), and what the store creates is for its
//! owner only (C13).
#![allow(clippy::unwrap_used)]
use jsr_store::{
    Kind, Options, Reader, Writer,
    disk::{Disk, RealDisk},
};
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
/// Windows: the ordinary user cannot make a symbolic link without Developer Mode; the tests
/// that need one are left out of the Windows run (tools/windows/left-out.tsv).
#[cfg(windows)]
use std::os::windows::fs::symlink_file as symlink;
use std::{fs, path::PathBuf, sync::Arc};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Scratch(PathBuf);
impl Scratch {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jsr-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn index(scratch: &Scratch) -> Result<(PathBuf, String, Vec<u8>)> {
    let folder = scratch.0.join("index");
    fs::create_dir(&folder)?;
    let disk = Arc::new(RealDisk::new(&folder));
    let mut w = Writer::open(disk.clone(), Options::small())?;
    for n in 0u32..40 {
        w.put(&n.to_be_bytes(), &[b'i'; 30])?;
    }
    w.commit()?;
    let table = disk
        .list()?
        .into_iter()
        .find(|e| e.name.starts_with("run-"))
        .ok_or("no table file")?;
    let bytes = fs::read(folder.join(&table.name))?;
    Ok((folder, table.name, bytes))
}

#[test]
fn a_link_in_a_file_s_place_is_not_followed() -> Result {
    let scratch = Scratch::new("link");
    let (folder, table, own) = index(&scratch)?;
    // An outside file of the same length, with other bytes.
    let outside = scratch.0.join("outside");
    fs::write(&outside, vec![b'o'; own.len()])?;
    let name = folder.join(&table);
    let aside = folder.join("aside");
    fs::rename(&name, &aside)?;
    symlink(&outside, &name)?;
    let disk = RealDisk::new(&folder);
    for attempt in [
        disk.read(&table, 0, own.len()).map(drop),
        disk.lock(&table, true).map(drop),
        disk.lock(&table, false).map(drop),
    ] {
        assert_eq!(
            attempt.err().map(|e| e.kind),
            Some(Kind::Refused),
            "a link in a store file's place was used"
        );
    }
    assert!(disk.create(&table, b"written through").is_err());
    assert_eq!(fs::read(&outside)?, vec![b'o'; own.len()]);
    assert!(
        Reader::open(Arc::new(RealDisk::new(&folder)), Options::small())
            .and_then(|r| r.check())
            .is_err()
    );
    Ok(())
}

/// While another thread swaps a table file with a link to an outside file, back and forth, a
/// read gives the index's own bytes or fails; it never gives the outside file's bytes.
#[test]
fn a_swap_during_opening_never_gives_outside_bytes() -> Result {
    let scratch = Scratch::new("swap");
    let (folder, table, own) = index(&scratch)?;
    let outside = scratch.0.join("outside");
    fs::write(&outside, vec![b'o'; own.len()])?;
    let name = folder.join(&table);
    let aside = folder.join("aside");
    let link = folder.join("link");
    let rounds = 3000;
    let (mut read_own, mut refused) = (0, 0);
    std::thread::scope(|scope| -> Result {
        let swapper = scope.spawn(|| {
            for _ in 0..rounds {
                // The name leads to the link, then to the file again; each change is one rename.
                symlink(&outside, &link).unwrap();
                fs::rename(&name, &aside).unwrap();
                fs::rename(&link, &name).unwrap();
                fs::rename(&aside, &name).unwrap();
            }
        });
        let disk = RealDisk::new(&folder);
        while !swapper.is_finished() {
            match disk.read(&table, 0, own.len()) {
                Ok(bytes) => {
                    assert!(bytes == own, "a read gave bytes of the outside file");
                    read_own += 1;
                }
                Err(_) => refused += 1,
            }
        }
        swapper.join().unwrap();
        Ok(())
    })?;
    eprintln!("swap: rounds={rounds} own={read_own} refused={refused}");
    assert_eq!(fs::read(&outside)?, vec![b'o'; own.len()]);
    Ok(())
}

/// Unix only: Windows has no owner mode bits; there a file takes its folder's access list.
#[cfg(unix)]
#[test]
fn what_the_store_creates_is_for_its_owner_only() -> Result {
    let scratch = Scratch::new("owner");
    let (folder, ..) = index(&scratch)?;
    let mode =
        |path: &PathBuf| -> Result<u32> { Ok(fs::metadata(path)?.permissions().mode() & 0o777) };
    let mut files = 0;
    for entry in fs::read_dir(&folder)? {
        let path = entry?.path();
        assert_eq!(
            mode(&path)? & 0o077,
            0,
            "{} is open to others",
            path.display()
        );
        files += 1;
    }
    assert!(files >= 5);
    // A folder that existed keeps its own permissions; the files in it are private all the same.
    let existing = scratch.0.join("existing");
    fs::create_dir(&existing)?;
    fs::set_permissions(&existing, fs::Permissions::from_mode(0o755))?;
    let mut w = Writer::open(Arc::new(RealDisk::new(&existing)), Options::small())?;
    w.put(b"k", b"v")?;
    w.commit()?;
    assert_eq!(mode(&existing)?, 0o755);
    for entry in fs::read_dir(&existing)? {
        let path = entry?.path();
        assert_eq!(
            mode(&path)? & 0o077,
            0,
            "{} is open to others",
            path.display()
        );
    }
    Ok(())
}

/// Every block used to open its file anew. Now a file stays open while its commit is read; it is
/// never trusted past a listing, and never under a name this disk gave to something else.
#[test]
fn a_file_stays_open_while_it_is_read_and_no_longer() {
    let scratch = Scratch::new("reading");
    let folder = scratch.0.join("index");
    let disk = RealDisk::new(&folder);
    disk.prepare().unwrap();
    let make = |name: &str, bytes: &[u8]| {
        disk.create(name, bytes).unwrap();
        disk.flush(name).unwrap();
    };
    make("run-1", b"first");
    make("commit-1", b"named");
    assert_eq!(disk.read("run-1", 0, 5).unwrap(), b"first");
    assert_eq!(disk.read("commit-1", 0, 5).unwrap(), b"named");
    std::fs::remove_file(folder.join("run-1")).unwrap();
    std::fs::remove_file(folder.join("commit-1")).unwrap();
    assert_eq!(disk.read("run-1", 1, 3).unwrap(), b"irs");
    assert_eq!(disk.length("run-1").unwrap(), 5);
    assert!(disk.read("run-1", 4, 2).is_err(), "past the end");
    assert!(
        disk.read("commit-1", 0, 5).is_err(),
        "not an unchanging file"
    );
    disk.list().unwrap();
    assert!(disk.read("run-1", 0, 5).is_err(), "kept past a listing");

    make("run-1", b"again");
    assert_eq!(disk.read("run-1", 0, 5).unwrap(), b"again");
    disk.remove("run-1").unwrap();
    assert!(disk.read("run-1", 0, 5).is_err(), "kept past its removal");
    assert!(disk.length("run-1").is_err());
    make("run-1", b"third");
    assert_eq!(disk.read("run-1", 0, 5).unwrap(), b"third");
}

/// Threads that read one file at once each get their own part.
#[test]
fn threads_share_an_open_file_and_not_its_position() {
    let scratch = Scratch::new("sharing");
    let disk = RealDisk::new(scratch.0.join("index"));
    disk.prepare().unwrap();
    let bytes: Vec<u8> = (0..64u32).flat_map(|n| [n as u8; 512]).collect();
    disk.create("piece-1", &bytes).unwrap();
    disk.flush("piece-1").unwrap();
    std::thread::scope(|threads| {
        for start in 0..8u64 {
            let disk = &disk;
            threads.spawn(move || {
                for turn in 0..2_000u64 {
                    let n = (start * 7 + turn) % 64;
                    let read = disk.read("piece-1", n * 512, 512).unwrap();
                    assert!(read.iter().all(|b| *b == n as u8));
                }
            });
        }
    });
}

/// However many files an index has, few stay open.
#[cfg(target_os = "linux")]
#[test]
fn few_files_stay_open() {
    let scratch = Scratch::new("few");
    let folder = scratch.0.join("index");
    let disk = RealDisk::new(&folder);
    disk.prepare().unwrap();
    for n in 0..100 {
        let name = format!("rec-{n}");
        disk.create(&name, b"x").unwrap();
        disk.flush(&name).unwrap();
        disk.read(&name, 0, 1).unwrap();
    }
    let open = std::fs::read_dir("/proc/self/fd").unwrap();
    let ours = open
        .filter_map(|fd| std::fs::read_link(fd.ok()?.path()).ok())
        .filter(|at| at.starts_with(&folder))
        .count();
    assert_eq!(ours, 32);
}
