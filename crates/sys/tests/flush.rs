#[test]
fn nonexistent_directory_is_an_error() {
    assert!(
        jsr_sys::flush_directory(std::path::Path::new("/no-such-justsearch-folder/absent"))
            .is_err()
    );
}
