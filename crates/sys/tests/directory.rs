#![allow(clippy::unwrap_used)]
//! A directory opened by `open_directory` is read through its held path, whatever its name
//! leads to afterwards; one reached through a link is refused.
#[cfg(target_os = "linux")]
#[test]
fn an_opened_directory_is_read_through_what_holds_it() {
    use std::fs;
    let tmp = std::env::temp_dir().join(format!("jsr-sys-dir-{}", std::process::id()));
    fs::create_dir_all(tmp.join("top/d")).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    fs::write(tmp.join("top/d/mine.txt"), "x").unwrap();
    fs::create_dir_all(tmp.join("copy/d")).unwrap();
    fs::write(tmp.join("copy/d/alien.txt"), "y").unwrap();
    let dir = tmp.join("top/d");
    let (held, path) = jsr_sys::open_directory(&dir).unwrap().unwrap();
    // The folder above is replaced by a link to a copy: the held path still lists the
    // directory that was opened, and its entries' metadata are that directory's.
    fs::rename(tmp.join("top"), tmp.join("top.old")).unwrap();
    std::os::unix::fs::symlink(tmp.join("copy"), tmp.join("top")).unwrap();
    let names: Vec<_> = fs::read_dir(&path)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["mine.txt"]);
    assert!(
        fs::symlink_metadata(path.join("mine.txt"))
            .unwrap()
            .is_file()
    );
    drop(held);
    // Opened now, through the link above it or as a link itself, it is refused.
    let refused = jsr_sys::open_directory(&dir).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput);
    std::os::unix::fs::symlink(tmp.join("copy/d"), tmp.join("link")).unwrap();
    assert!(jsr_sys::open_directory(&tmp.join("link")).is_err());
    fs::remove_dir_all(tmp).unwrap();
}

/// A subfolder opened through a held folder is that folder's entry; a file opened through it
/// passes `opened_below` only where its path inside holds no link.
#[cfg(target_os = "linux")]
#[test]
fn a_subfolder_and_a_file_are_opened_through_the_held_folder() {
    use std::fs;
    let tmp = std::env::temp_dir().join(format!("jsr-sys-below-{}", std::process::id()));
    fs::create_dir_all(tmp.join("root/sub")).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    fs::write(tmp.join("root/sub/mine.txt"), "mine").unwrap();
    fs::create_dir_all(tmp.join("other/sub")).unwrap();
    fs::write(tmp.join("other/sub/mine.txt"), "alien").unwrap();
    let (root, held) = jsr_sys::open_directory(&tmp.join("root")).unwrap().unwrap();
    // An ordinary folder is put at the root's path: the held root still reads the original.
    fs::rename(tmp.join("root"), tmp.join("root.old")).unwrap();
    fs::rename(tmp.join("other"), tmp.join("root")).unwrap();
    let (sub, sub_held) = jsr_sys::open_bound_directory(&held.join("sub")).unwrap();
    let names: Vec<_> = fs::read_dir(&sub_held)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["mine.txt"]);
    let relative = std::path::Path::new("sub/mine.txt");
    let file = jsr_sys::open_listed(&held.join(relative)).unwrap();
    jsr_sys::opened_below(&file, &held, relative).unwrap();
    assert_eq!(fs::read_to_string(held.join(relative)).unwrap(), "mine");
    // A link inside, or in the subfolder's place, is refused.
    fs::rename(tmp.join("root.old/sub"), tmp.join("root.old/sub.real")).unwrap();
    std::os::unix::fs::symlink(tmp.join("root.old/sub.real"), tmp.join("root.old/sub")).unwrap();
    let through = jsr_sys::open_listed(&held.join(relative)).unwrap();
    assert!(jsr_sys::opened_below(&through, &held, relative).is_err());
    assert!(jsr_sys::open_bound_directory(&held.join("sub")).is_err());
    drop((root, sub));
    fs::remove_dir_all(tmp).unwrap();
}
