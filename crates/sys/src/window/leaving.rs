//! A closed window ends its program, whatever the window's own thread still waits for: the limit
//! it keeps itself is of no use while the web view or the system does not come back to it.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const STEP: Duration = Duration::from_millis(500);
/// Twelve seconds; the window's own limit is eight.
pub(super) const STEPS: u32 = 24;

/// Set while the last message stands: it stays until it is read.
#[derive(Clone, Default)]
pub(super) struct Reading(Arc<AtomicBool>);

impl Reading {
    pub(super) fn during(&self, message: impl FnOnce()) {
        self.0.store(true, Ordering::Release);
        message();
        self.0.store(false, Ordering::Release);
    }
}

/// Ends the program after so many steps. They are slept and not read from a clock, so that a
/// computer that slept meanwhile leaves its time to what is still being saved.
pub(super) fn watch(steps: u32, reading: &Reading) {
    let reading = reading.clone();
    let _ = thread::Builder::new()
        .name("letter-leaving".into())
        .spawn(move || {
            let mut left = steps;
            while left > 0 || crate::installed::planted("window-outlives-closing") {
                thread::sleep(STEP);
                if !reading.0.load(Ordering::Acquire)
                    || crate::installed::planted("last-message-cut-off")
                {
                    left = left.saturating_sub(1);
                }
            }
            end(1);
        });
}

/// Ends this program without what the libraries in it do at an end.
#[cfg(windows)]
pub(super) fn end(code: i32) -> ! {
    jsr_confine::page::end_self(code.unsigned_abs());
    std::process::exit(code)
}
#[cfg(not(windows))]
pub(super) fn end(code: i32) -> ! {
    use nix::sys::signal::{Signal, raise};
    let _ = raise(Signal::SIGKILL);
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        env,
        process::{Command, Stdio},
        time::Instant,
    };

    /// How long a program lives whose window thread never comes back, up to `most`.
    fn lives(message: &str, most: Duration) -> Option<Duration> {
        let began = Instant::now();
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "window::leaving::tests::a_program_that_hangs"])
            .args(["--ignored", "--test-threads=1"])
            .env("JSR_LAST_MESSAGE", message)
            // Its own lines would stand in the middle of this test's.
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        while began.elapsed() < most {
            if let Some(end) = child.try_wait().unwrap() {
                assert!(!end.success());
                return Some(began.elapsed());
            }
            thread::sleep(Duration::from_millis(20));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        None
    }

    #[test]
    #[ignore = "started by the tests below as a program of its own"]
    fn a_program_that_hangs() {
        let Ok(message) = env::var("JSR_LAST_MESSAGE") else {
            return;
        };
        let reading = Reading::default();
        watch(2, &reading);
        reading.during(|| thread::sleep(Duration::from_millis(message.parse().unwrap())));
        thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_closed_window_ends_its_program_though_its_thread_hangs() {
        let lived = lives("0", Duration::from_secs(8));
        assert!(lived.is_some(), "the program stayed");
    }

    #[test]
    fn the_last_message_stays_until_it_is_read() {
        let lived = lives("2500", Duration::from_secs(10)).unwrap();
        assert!(lived >= Duration::from_millis(2500), "gone after {lived:?}");
    }
}
