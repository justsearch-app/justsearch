//! Private capture of genuine RealDisk lock descriptions; no production API or unsafe code.
#![allow(clippy::unwrap_used)]
use super::*;
use std::cell::RefCell;

thread_local! {
    static COPIES: RefCell<Option<Vec<File>>> = const { RefCell::new(None) };
}
pub(super) fn retain(file: &File) {
    COPIES.with_borrow_mut(|copies| {
        if let Some(copies) = copies {
            copies.push(file.try_clone().unwrap());
        }
    });
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::{Options, Reader, Writer};

    struct Copies;
    impl Copies {
        fn new() -> Self {
            COPIES.with_borrow_mut(|copies| *copies = Some(Vec::new()));
            Self
        }
        fn count(&self) -> usize {
            COPIES.with_borrow(|copies| copies.as_ref().unwrap().len())
        }
    }
    impl Drop for Copies {
        fn drop(&mut self) {
            COPIES.with_borrow_mut(|copies| *copies = None);
        }
    }
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("jsr-lockcopies-{tag}-{}", std::process::id()));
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
    fn writer_unlocks_while_a_duplicate_stays_open() {
        let scratch = Scratch::new("writer");
        let disk = Arc::new(RealDisk::new(&scratch.0));
        drop(Writer::open(disk.clone(), Options::small()).unwrap());
        let copies = Copies::new();
        let writer = Writer::open(disk.clone(), Options::small()).unwrap();
        assert_eq!(copies.count(), 1);
        for _ in 0..2 {
            assert_eq!(
                Writer::open(disk.clone(), Options::small())
                    .err()
                    .unwrap()
                    .kind,
                Kind::Locked
            );
        }
        drop(writer);
        let reopened = Writer::open(disk.clone(), Options::small()).unwrap();
        assert_eq!(copies.count(), 2);
        assert_eq!(
            Writer::open(disk, Options::small()).err().unwrap().kind,
            Kind::Locked
        );
        drop(reopened);
    }

    #[test]
    fn last_reader_unlocks_its_pin_while_duplicates_stay_open() {
        let scratch = Scratch::new("readers");
        let disk = Arc::new(RealDisk::new(&scratch.0));
        let mut writer = Writer::open(disk.clone(), Options::small()).unwrap();
        writer.put(b"k", b"old").unwrap();
        writer.commit().unwrap();
        let number = writer.commit_number();
        let pin = crate::manifest::lock_name(number);
        let commit = crate::manifest::commit_name(number);
        let copies = Copies::new();
        let first = Reader::open(disk.clone(), Options::small()).unwrap();
        let last = Reader::open(disk.clone(), Options::small()).unwrap();
        assert_eq!(copies.count(), 2);
        drop(first);
        assert_eq!(disk.lock(&pin, false).err().unwrap().kind, Kind::Locked);
        writer.put(b"k", b"new").unwrap();
        writer.commit().unwrap();
        assert!(scratch.0.join(&commit).exists());
        assert_eq!(last.get(b"k").unwrap(), Some(b"old".to_vec()));
        drop(last);
        drop(disk.lock(&pin, false).unwrap().unwrap());
        writer.put(b"k", b"newest").unwrap();
        writer.commit().unwrap();
        assert!(!scratch.0.join(commit).exists());
        assert!(!scratch.0.join(pin).exists());
    }

    #[test]
    fn failed_writer_open_unlocks_while_a_duplicate_stays_open() {
        let scratch = Scratch::new("failed");
        let disk = Arc::new(RealDisk::new(&scratch.0));
        drop(Writer::open(disk.clone(), Options::small()).unwrap());
        // Recovery tries to remove unknown entries after it takes the writer lock. A
        // directory cannot be removed as a file, giving a real disk error at that point.
        let obstacle = scratch.0.join("obstacle");
        fs::create_dir(&obstacle).unwrap();
        let copies = Copies::new();
        assert_eq!(
            Writer::open(disk.clone(), Options::small())
                .err()
                .unwrap()
                .kind,
            Kind::Io
        );
        assert_eq!(
            copies.count(),
            1,
            "the failed open must have acquired the lock"
        );
        fs::remove_dir(obstacle).unwrap();
        drop(Writer::open(disk, Options::small()).unwrap());
        assert_eq!(copies.count(), 2);
    }

    #[test]
    fn every_real_hold_unlocks_while_duplicates_stay_open() {
        let scratch = Scratch::new("holds");
        let disk = RealDisk::new(&scratch.0);
        let copies = Copies::new();
        let created = disk.create_held("lock", b"").unwrap();
        drop(created);
        for shared in [false, true] {
            let hold = disk.lock("lock", shared).unwrap().unwrap();
            assert_eq!(disk.lock("lock", false).err().unwrap().kind, Kind::Locked);
            drop(hold);
            drop(disk.lock("lock", false).unwrap().unwrap());
        }
        assert_eq!(copies.count(), 5);
        disk.flush("lock").unwrap();
    }
}
