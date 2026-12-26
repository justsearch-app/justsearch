//! Alone in its file: the setting holds for the whole process.
#![cfg(all(target_os = "linux", target_env = "gnu"))]
use std::{fs, hint::black_box, io};

/// What the process holds in memory, in MB.
fn held() -> io::Result<u64> {
    let status = fs::read_to_string("/proc/self/status")?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let kb = line.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok());
    kb.map(|kb| kb / 1024)
        .ok_or_else(|| io::Error::other("no VmRSS"))
}

#[test]
fn closed_files_go_back_to_the_system_also_after_a_very_large_one() -> io::Result<()> {
    assert!(jsr_confine::memory::return_large_blocks());
    // By itself glibc would from here on keep every block smaller than this one.
    drop(black_box(vec![1u8; 24 << 20]));
    let before = held()?;
    // Eight files of 10 MB; something small stays behind each, as a card or a name does.
    let mut files = Vec::new();
    let mut names = Vec::new();
    for n in 0..8u8 {
        files.push(black_box(vec![n | 1; 10 << 20]));
        names.push(black_box(vec![n; 100_000]));
    }
    assert!(held()? >= before + 80);
    drop(files);
    let after = held()?;
    assert!(after <= before + 10, "{before} MB before, {after} MB after");
    assert_eq!(names.len(), 8);
    Ok(())
}
