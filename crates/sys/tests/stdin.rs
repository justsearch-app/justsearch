//! A real child with a regular file on stdin exercises both borrowed ownership and seeking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::io::{Read, Seek, SeekFrom};
#[test]
fn stdin_is_a_borrowed_seekable_file() {
    if std::env::var_os("JSR_STDIN_TEST_CHILD").is_some() {
        let mut file = jsr_sys::stdin_file().unwrap();
        let mut first = [0; 5];
        file.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"alpha");
        file.seek(SeekFrom::Start(0)).unwrap();
        drop(file);
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"alpha beta");
        return;
    }
    let path = std::env::temp_dir().join(format!("jsr-stdin-test-{}", std::process::id()));
    std::fs::write(&path, b"alpha beta").unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "stdin_is_a_borrowed_seekable_file",
            "--nocapture",
        ])
        .env("JSR_STDIN_TEST_CHILD", "1")
        .stdin(std::fs::File::open(&path).unwrap())
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
#[test]
fn native_path_bytes_round_trip() {
    let name = std::ffi::OsString::from("a-ä-文");
    assert_eq!(jsr_sys::os_string(name.as_encoded_bytes()).unwrap(), name);
}
#[cfg(unix)]
#[test]
fn invalid_text_path_bytes_round_trip() {
    use std::os::unix::ffi::OsStrExt;
    assert_eq!(
        jsr_sys::os_string(b"bad-\xff")
            .unwrap()
            .as_os_str()
            .as_bytes(),
        b"bad-\xff"
    );
}
