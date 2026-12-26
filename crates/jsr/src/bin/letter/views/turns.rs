//! Whose turn it is to have a helper, and work that is not waited for longer than it may take.
use super::{HELPERS, LOOKS};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Helpers {
    files: Arc<Turns>,
    part: Arc<Turns>,
}

impl Default for Helpers {
    fn default() -> Self {
        Self {
            files: Arc::new(Turns::new(HELPERS)),
            part: Arc::new(Turns::new(1)),
        }
    }
}

impl Helpers {
    /// The list has a helper of its own: it never waits for the files that are open.
    pub fn turns(&self, part: bool) -> Arc<Turns> {
        if part && !jsr_engine::plant("desktop-list-waits-for-files") {
            self.part.clone()
        } else {
            self.files.clone()
        }
    }
}

/// Whose turn it is to have a helper.
pub struct Turns {
    most: usize,
    taken: Mutex<usize>,
    given_back: Condvar,
}

pub struct Turn(Arc<Turns>);

impl Turns {
    pub fn new(most: usize) -> Self {
        Self {
            most,
            taken: Mutex::default(),
            given_back: Condvar::new(),
        }
    }

    /// None when it did not come in time, or the view was closed meanwhile.
    pub fn wait(self: &Arc<Self>, limit: Duration, closed: impl Fn() -> bool) -> Option<Turn> {
        let end = Instant::now() + limit;
        let mut taken = self.taken.lock().unwrap_or_else(|e| e.into_inner());
        while *taken >= self.most && !jsr_engine::plant("desktop-helpers-without-limit") {
            if closed() || Instant::now() >= end {
                return None;
            }
            taken = self
                .given_back
                .wait_timeout(taken, Duration::from_millis(50))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        *taken += 1;
        Some(Turn(self.clone()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *self.0.taken.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.given_back.notify_all();
    }
}

/// Work on a file that may hang, on a thread of its own. None when it did not end in time; the
/// thread then ends whenever the drive lets it, and only so many may be left behind.
pub fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    static RUNNING: AtomicUsize = AtomicUsize::new(0);
    struct Count;
    impl Drop for Count {
        fn drop(&mut self) {
            RUNNING.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let before = RUNNING.fetch_add(1, Ordering::Relaxed);
    let count = Count;
    if before >= LOOKS {
        return None;
    }
    let (done, answer) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("letter-file".into())
        .spawn(move || {
            let _count = count;
            let _ = done.send(work());
        })
        .ok()?;
    if jsr_engine::plant("desktop-dead-drive-waited-for") {
        return answer.recv_timeout(limit * 200).ok();
    }
    answer.recv_timeout(limit).ok()
}
