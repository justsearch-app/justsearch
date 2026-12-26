use std::{path::Path, process::Command};

/// Makes a written test program runnable at once, with this mode. A process another test forks
/// inherits every file open here, and Linux starts no program that is still open for writing
/// (error 26). A process of its own puts a copy in the file's place, so this one never has the
/// program open.
#[allow(dead_code)]
pub fn make_runnable(path: impl AsRef<Path>, mode: u32) {
    let made = Command::new("/bin/sh")
        .args([
            "-ec",
            r#"cp "$1" "$1.new"; chmod "$2" "$1.new"; mv -f "$1.new" "$1""#,
            "sh",
        ])
        .arg(path.as_ref())
        .arg(format!("{mode:o}"))
        .status();
    assert!(made.unwrap().success());
}
