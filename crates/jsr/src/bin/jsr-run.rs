//! `jsr-run`: the run without a console, which the system's scheduler starts. On Windows a console program started by the scheduler opens a window at every
//! start; this one has none. It takes nothing or exactly `--light`.
#![windows_subsystem = "windows"]
fn main() -> std::process::ExitCode {
    jsr::scheduled()
}
