//! The days the files are of, ready for the order "Newest first" and for the filter by days. They
//! are worked out once in the background and kept beside the index; a search takes what is there
//! and waits only a moment for the rest.
use crate::identity::Result;
use jsr_api::{Mine, gather::days::Days};
use jsr_engine::OwnTimes;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const NAME: &str = jsr_api::gather::days::FILE;
/// So long a search waits for the days of new files.
const PATIENCE: Duration = Duration::from_millis(1200);
/// Of very many files what is known so far is saved and handed out this often.
const PORTION: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    /// The index asked for last, and how many were asked for by now.
    last: String,
    asked: u64,
    /// Up to which of them the days are known, and whether that ended well.
    done: u64,
    whole: bool,
    times: Arc<OwnTimes>,
    stop: bool,
}

#[derive(Clone, Default)]
pub struct OwnDays(Arc<(Mutex<State>, Condvar)>);

impl OwnDays {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Begins at once, so that the first list by days rarely waits.
    pub fn start(programs: PathBuf) -> std::io::Result<Self> {
        let days = Self::default();
        days.state().asked = 1;
        let own = days.clone();
        thread::Builder::new()
            .name("letter-days".into())
            .spawn(move || own.work(&programs))?;
        Ok(days)
    }

    /// The days known now, and whether those of every file of this index are among them.
    pub fn of(&self, at: &str, current: impl Fn() -> bool) -> (Arc<OwnTimes>, bool) {
        let mut state = self.state();
        if state.last != at {
            at.clone_into(&mut state.last);
            state.asked += 1;
            self.0.1.notify_all();
        }
        let (turn, until) = (state.asked, Instant::now() + PATIENCE);
        while state.done < turn && current() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let step = left.min(Duration::from_millis(50));
            state = match self.0.1.wait_timeout(state, step) {
                Ok((state, _)) => state,
                Err(e) => e.into_inner().0,
            };
        }
        (state.times.clone(), state.done >= turn && state.whole)
    }

    pub fn stop(&self) {
        self.state().stop = true;
        self.0.1.notify_all();
    }

    fn work(&self, programs: &Path) {
        let mut days = None;
        loop {
            let turn = {
                let waits = |state: &mut State| !state.stop && state.asked == state.done;
                let state = self.0.1.wait_while(self.state(), waits);
                let state = state.unwrap_or_else(|e| e.into_inner());
                if state.stop {
                    return;
                }
                state.asked
            };
            // What goes wrong is tried again with the next index; until then lists go by change.
            let whole = self.round(programs, &mut days).is_ok();
            let mut state = self.state();
            (state.done, state.whole) = (turn, whole);
            self.0.1.notify_all();
        }
    }

    fn round(&self, programs: &Path, kept: &mut Option<Days>) -> Result<()> {
        let mine = Mine::new(programs).map_err(|e| e.to_string())?;
        let index = mine.open_recorded().map_err(|e| e.to_string())?;
        let path = mine.places().data.join(NAME);
        let days = kept.get_or_insert_with(|| Days::read(&path));
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_secs());
        let offset = jsr_sys::local_offset(i64::try_from(now).unwrap_or(0)).unwrap_or(0);
        loop {
            let until = Instant::now() + PORTION;
            let go = || Instant::now() < until && !self.state().stop;
            let (new, whole) = days.fill(&index, go).map_err(|e| e.to_string())?;
            let times = days.times(&index, offset).map_err(|e| e.to_string())?;
            self.state().times = Arc::new(times);
            // The days of a file that is gone go, too.
            let gone = whole && days.forget(&index).map_err(|e| e.to_string())?;
            if new > 0 || gone {
                mine.keep_days(days, &index).map_err(|e| e.to_string())?;
            }
            if whole || self.state().stop {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_waits_a_moment_for_the_days_and_goes_on_without_them() {
        let days = OwnDays::default();
        let begun = Instant::now();
        // Nothing works them out here.
        let (times, whole) = days.of("1", || true);
        assert!(times.is_empty() && !whole);
        assert!((PATIENCE..PATIENCE * 5).contains(&begun.elapsed()));
        // Typed on: not even that long.
        let begun = Instant::now();
        assert!(!days.of("2", || false).1 && begun.elapsed() < PATIENCE);
        // Once they are there nobody waits, until the files are read anew.
        {
            let mut state = days.state();
            (state.done, state.whole) = (state.asked, true);
        }
        let begun = Instant::now();
        assert!(days.of("2", || true).1 && begun.elapsed() < PATIENCE);
        assert!(!days.of("3", || false).1);
    }
}
