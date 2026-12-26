//! The README describes the store's lasting form: its options, the markers of its files and the
//! constants of its key filters (outside check C11, lexical presence only).

#[test]
fn readme_names_the_options_markers_and_filter_constants() {
    let readme = include_str!("../README.md");
    for word in [
        "cache_bytes",
        "table_file_bytes",
        "run_fanout",
        "upkeep_bytes",
    ] {
        assert!(
            readme.contains(word),
            "README does not name the option {word}"
        );
    }
    for word in [
        "JSCOM001",
        "JSRUN001",
        "bf58476d1ce4e5b9",
        "94d049bb133111eb",
    ] {
        assert!(readme.contains(word), "README does not name {word}");
    }
}
