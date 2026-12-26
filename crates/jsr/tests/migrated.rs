//! Migrated small cases. Python is used only for JSON and generated ZIP/PDF fixtures.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::panic)]
fn case(name: &str) {
    let out = std::process::Command::new("python3")
        .args([
            "-B",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/cases.py"),
            env!("CARGO_BIN_EXE_jsr"),
            name,
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
#[test]
fn b1_all_outcomes_native_names_markers_and_roots() {
    case("B1");
}
#[test]
fn b5_moves_copies_fingerprint_once_without_reading() {
    case("B5");
}
#[test]
fn b8_empty_omitted_unreadable_and_deep_folders() {
    case("B8");
}
#[test]
fn root_addition_order() {
    case("root-addition-order");
}
#[test]
fn cross_root_ties() {
    case("cross-root-ties");
}
#[test]
fn unreadable_return() {
    case("unreadable-return");
}
#[test]
fn readonly_source() {
    case("readonly-source");
}
#[test]
fn walk_bound_retention() {
    case("walk-bound-retention");
}
#[test]
fn b13_legacy_folder_refused_unchanged() {
    case("B13");
}
#[test]
fn b11_real_character_bound() {
    case("B11-chars");
}
#[test]
fn d2_incomplete_and_unseen_coverage() {
    case("D2");
}
#[test]
fn d7_unchanged_run_has_no_commit_or_readers() {
    case("D7");
}
#[test]
fn equal_row_permission_refusal_never_commits_again() {
    case("equal-row");
}
#[test]
fn d14_dangling_and_dotdot_roots() {
    case("D14");
}
#[test]
fn d15_docx_and_long_author() {
    case("D15-author");
}
#[test]
fn pdf_form_bound_propagates_cut() {
    case("pdf-form-bound");
}

#[test]
fn lower_died_bound_through_the_real_jsr_helper() {
    case("lower-died-bound");
}
