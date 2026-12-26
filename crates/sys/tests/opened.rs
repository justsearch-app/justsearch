#![allow(clippy::unwrap_used)]

// Unix only: on Windows `opened_without_links` compares the kinds of file alone (README).
#[cfg(unix)]
#[test]
fn opened_file_identity_rejects_last_component_swaps() {
    use std::fs::{self, File};
    use std::os::unix::fs::symlink;
    let tmp = std::env::temp_dir().join(format!("jsr-sys-open-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    let path = tmp.join("file");
    fs::write(&path, "safe").unwrap();
    let opened = File::open(&path).unwrap();
    assert!(jsr_sys::opened_without_links(&opened, &path).is_ok());
    fs::rename(&path, tmp.join("old")).unwrap();
    fs::write(&path, "replacement").unwrap();
    assert!(jsr_sys::opened_without_links(&opened, &path).is_err());
    fs::remove_file(&path).unwrap();
    symlink(tmp.join("old"), &path).unwrap();
    assert!(jsr_sys::opened_without_links(&File::open(&path).unwrap(), &path).is_err());
    fs::remove_dir_all(tmp).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn opened_file_rejects_a_swapped_parent() {
    use std::fs::{self, File};
    use std::os::unix::fs::symlink;
    let tmp = std::env::temp_dir().join(format!("jsr-sys-parent-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    fs::create_dir(tmp.join("parent")).unwrap();
    let path = tmp.join("parent/file");
    fs::write(&path, "safe").unwrap();
    fs::rename(tmp.join("parent"), tmp.join("moved")).unwrap();
    symlink(tmp.join("moved"), tmp.join("parent")).unwrap();
    assert!(jsr_sys::opened_without_links(&File::open(&path).unwrap(), &path).is_err());
    fs::remove_dir_all(tmp).unwrap();
}

/// A pipe swapped in for a listed file must not make the opening wait for a writer.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
fn opening_a_listed_file_does_not_wait_on_a_pipe() {
    use std::fs;
    use std::os::fd::AsRawFd;
    let tmp = std::env::temp_dir().join(format!("jsr-sys-pipe-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    let path = tmp.join("file");
    fs::write(&path, "safe").unwrap();
    // First on a regular file, where a missing flag fails this test instead of hanging it.
    let opened = jsr_sys::open_listed(&path).unwrap();
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", opened.as_raw_fd())).unwrap();
    let flags = info
        .lines()
        .find_map(|l| l.strip_prefix("flags:"))
        .unwrap()
        .trim();
    assert_ne!(
        u32::from_str_radix(flags, 8).unwrap() & 0o4000,
        0,
        "the opening may wait: {flags}"
    );
    assert!(jsr_sys::opened_without_links(&opened, &path).is_ok());
    assert_eq!(fs::read_to_string(&path).unwrap(), "safe");
    let mut text = String::new();
    std::io::Read::read_to_string(&mut &opened, &mut text).unwrap();
    assert_eq!(text, "safe");
    // Then the pipe itself, with no writer: opened at once and refused.
    fs::remove_file(&path).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let opened = jsr_sys::open_listed(&path).unwrap();
    assert!(jsr_sys::opened_without_links(&opened, &path).is_err());
    fs::remove_dir_all(tmp).unwrap();
}

/// Where the system cannot say by which path it holds the opened file, the file is refused:
/// no weaker comparison takes its place. Only a system that has no such list falls back to
/// the file's number on its disk.
#[test]
fn an_opened_file_whose_path_cannot_be_told_is_refused() {
    use std::fs::{self, File};
    use std::io;
    let tmp = std::env::temp_dir().join(format!("jsr-sys-told-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    let path = tmp.join("file");
    fs::write(&path, "safe").unwrap();
    let opened = File::open(&path).unwrap();
    // The same file under the same name, so the comparison of numbers would pass.
    let untold = jsr_sys::opened_as(&opened, &path, |_| {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no list of open files",
        ))
    });
    assert!(
        untold.is_err(),
        "the file was accepted without its real path"
    );
    assert!(jsr_sys::opened_as(&opened, &path, |_| Ok(Some(path.clone()))).is_ok());
    assert!(jsr_sys::opened_as(&opened, &path, |_| Ok(Some(tmp.join("elsewhere")))).is_err());
    assert!(jsr_sys::opened_as(&opened, &path, |_| Ok(None)).is_ok());
    fs::remove_dir_all(tmp).unwrap();
}

/// A lock counts only while its name leads to the locked file: not once the name is removed,
/// nor when another file is made under it, while the locked file is still held open.
#[test]
fn a_name_removed_or_made_again_no_longer_leads_to_the_open_file() {
    use std::fs::{self, File};
    let tmp = std::env::temp_dir().join(format!("jsr-sys-same-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let path = tmp.join("lock");
    fs::write(&path, "").unwrap();
    let held = File::open(&path).unwrap();
    held.try_lock_shared().unwrap();
    assert!(jsr_sys::same_file(&held, &path).unwrap());
    fs::remove_file(&path).unwrap();
    assert!(!jsr_sys::same_file(&held, &path).unwrap(), "removed");
    fs::write(&path, "").unwrap();
    assert!(!jsr_sys::same_file(&held, &path).unwrap(), "made again");
    let other = File::open(&path).unwrap();
    other.try_lock_shared().unwrap();
    assert!(
        !jsr_sys::same_file(&held, &path).unwrap(),
        "made again and locked"
    );
    assert!(jsr_sys::same_file(&other, &path).unwrap());
    drop((held, other));
    fs::remove_dir_all(tmp).unwrap();
}
