//! `jsr-run`, the run without a console that the system's scheduler starts (step 5, H11): a
//! person or a task gives it nothing or exactly `--light`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;

use personal_support::Home;
use std::{fs, path::Path, process::Command};

fn run_program(home: &Home, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jsr-run"));
    for (key, value) in home.command(&[]).get_envs() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    command.current_dir(&home.root).args(args).output().unwrap()
}

fn entries(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_run_program_takes_nothing_or_light_and_refuses_the_rest_writing_nothing() {
    let home = Home::new();
    for args in [
        &["run"][..],
        &["state"],
        &["--light", "--light"],
        &["--json"],
        &["--help"],
        &["-h"],
        &["run", "--light"],
        &["--light", "--bound", "slice-ms=1"],
        &["help"],
    ] {
        let output = run_program(&home, args);
        assert_eq!(output.status.code(), Some(64), "{args:?}: {output:?}");
        assert!(
            output.stdout.is_empty() && output.stderr.is_empty(),
            "{args:?}: {output:?}"
        );
        assert!(entries(&home.home()).is_empty(), "{args:?} wrote something");
    }
    for args in [&[][..], &["--light"]] {
        let output = run_program(&home, args);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    }
    // Without settings each start is skipped; the journal holds one skip line for both.
    let journal = fs::read_to_string(home.places.run.join("journal.log")).unwrap();
    assert_eq!(
        journal
            .lines()
            .filter(|line| line.starts_with("skip ") && line.ends_with(" reason=no-settings"))
            .count(),
        1,
        "{journal}"
    );
}
