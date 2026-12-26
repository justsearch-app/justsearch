//! Real disk holds end independently of other handles, including the unflushed creation.
#![allow(clippy::unwrap_used)]
use jsr_store::{
    Kind,
    disk::{Disk, RealDisk},
};
#[cfg(target_os = "linux")]
use jsr_store::{Options, Writer};
#[cfg(target_os = "linux")]
use std::sync::Arc;
use std::{fs, path::PathBuf};

struct Scratch(PathBuf);
impl Scratch {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jsr-locklife-{tag}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn created_hold_ends_before_the_disks_creation_handle_closes() {
    let scratch = Scratch::new("created");
    let disk = RealDisk::new(&scratch.0);
    let hold = disk.create_held("lock", b"").unwrap();
    assert_eq!(disk.lock("lock", false).err().unwrap().kind, Kind::Locked);
    drop(hold);
    let next = disk.lock("lock", false).unwrap().unwrap();
    assert_eq!(disk.lock("lock", false).err().unwrap().kind, Kind::Locked);
    drop(next);
    // The original creation handle is still retained until this flush.
    disk.flush("lock").unwrap();
    assert!(disk.lock("lock", false).unwrap().is_some());
}

/// Supplemental stress: the deterministic retained-duplicate checks establish the cause.
#[cfg(target_os = "linux")]
#[test]
fn writers_reopen_while_other_threads_start_processes() {
    let scratch = Scratch::new("spawn");
    let disk = Arc::new(RealDisk::new(&scratch.0));
    drop(Writer::open(disk.clone(), Options::small()).unwrap());
    let start = std::sync::Barrier::new(5);
    let refused = std::thread::scope(|scope| {
        let children: Vec<_> = (0..4)
            .map(|_| {
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    for _ in 0..500 {
                        assert!(
                            std::process::Command::new("/bin/true")
                                .status()
                                .unwrap()
                                .success()
                        );
                    }
                })
            })
            .collect();
        start.wait();
        let mut refused = Vec::new();
        for n in 0..2000 {
            match Writer::open(disk.clone(), Options::small()) {
                Ok(writer) => drop(writer),
                Err(error) => refused.push((n, error)),
            }
        }
        for child in children {
            child.join().unwrap();
        }
        refused
    });
    assert!(refused.is_empty(), "reopening refused: {refused:?}");
}
