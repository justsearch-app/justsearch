//! What a person can do about what they wait for: have one file read before the others, go on
//! with the battery, and see how far a download is.
use crate::identity::{Item, Result};
use jsr_api::{Mine, personal::next};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};

/// So many runs are begun for one request; the engine gives up sooner what it can't read.
const STARTS: u8 = 8;

/// "Read it next": the window's part in it. The request itself is a file beside the run's notes.
pub struct Next {
    /// A run is to begin for it as soon as none is in the way.
    due: bool,
    starts: u8,
}
impl Default for Next {
    /// A request the last window left behind is gone on with.
    fn default() -> Self {
        Self {
            due: true,
            starts: 0,
        }
    }
}
impl Next {
    pub fn ask(&mut self, programs: &Path, item: Item) -> Result<()> {
        let mine = Mine::new(programs).map_err(|e| e.to_string())?;
        // Of the person's own folders only: the files of the guide have settings of their own.
        item.check(&mine)?;
        next::ask(mine.places(), (item.root, item.path)).map_err(|e| e.to_string())?;
        *self = Self::default();
        Ok(())
    }

    pub fn due(&self) -> bool {
        self.due
    }

    /// Whether a run begins now for the files `asked` for.
    pub fn begins(&mut self, asked: usize) -> bool {
        self.due = false;
        let begins = asked > 0
            && (self.starts < STARTS || jsr_engine::plant("desktop-read-next-without-end"));
        self.starts += u8::from(begins && self.starts < STARTS);
        begins
    }

    /// A run ended. What it left of the request, or began too early to know of, has its turn.
    /// One that failed is no reason to begin at once again.
    pub fn ended(&mut self, code: Option<i32>) {
        self.due |= matches!(code, Some(0 | 3));
    }
}

/// The files asked for that are still to be read, by the name the page knows them by.
pub fn asked(mine: &Mine, found: &next::Standing) -> Vec<Value> {
    if found.answered {
        next::tidy(mine.places());
    }
    found
        .files
        .iter()
        .cloned()
        .filter_map(|(root, path)| {
            let item = Item {
                root,
                path,
                ..Item::default()
            };
            Some(item.describe().ok()?["identity"].take())
        })
        .collect()
}

/// "Go on with the battery" holds until the computer is on mains power once again.
pub fn on_battery(wanted: bool, mains: bool) -> bool {
    wanted && (!mains || jsr_engine::plant("desktop-battery-for-good"))
}

/// Whether the first file of an answer fits the question, and isn't only the closest there is.
pub fn fits(first: &Value) -> bool {
    !first.is_null()
        && (first["less"] != true || jsr_engine::plant("desktop-again-takes-the-closest"))
}

/// How fast a download goes, from what came in the last half minute.
#[derive(Default)]
pub struct Speed {
    name: String,
    seen: VecDeque<(Instant, u64)>,
}
const LATELY: Duration = Duration::from_secs(30);
/// Before that a speed says little: the first seconds are slow.
const ENOUGH: Duration = Duration::from_secs(5);
impl Speed {
    /// Seconds until `size` bytes are here, when `bytes` are now.
    pub fn left(&mut self, name: &str, (bytes, size): (u64, u64), now: Instant) -> Option<u64> {
        if self.name != name || self.seen.back().is_some_and(|(_, last)| *last > bytes) {
            self.name = name.to_owned();
            self.seen.clear();
        }
        self.seen.push_back((now, bytes));
        while self.seen.len() > 2 && now - self.seen[1].0 >= LATELY {
            self.seen.pop_front();
        }
        let (since, had) = *self.seen.front()?;
        let (took, came) = ((now - since).as_secs_f64(), bytes - had);
        let enough = now - since >= ENOUGH || jsr_engine::plant("desktop-download-time-at-once");
        (enough && came > 0)
            .then(|| (size.saturating_sub(bytes) as f64 * took / came as f64) as u64)
    }
}

/// The download that goes on now, for the page. `ours`: this window began it and can stop it.
pub fn download(mine: &Mine, state: &Value, ours: bool, speed: &mut Speed) -> Value {
    // Most of the time there is none, and then no listing is asked for.
    let going = |model: &Value| matches!(model["state"].as_str(), Some("fetching" | "checking"));
    let any = state["models"]
        .as_array()
        .is_some_and(|all| all.iter().any(going));
    if !any && !ours {
        return Value::Null;
    }
    let Ok(listing) = mine.models() else {
        return Value::Null;
    };
    let mut models = listing.models.iter();
    let Some(one) = models.find(|m| matches!(m.status.state, "fetching" | "checking")) else {
        return Value::Null;
    };
    let left = one
        .bytes
        .and_then(|bytes| speed.left(one.name, (bytes, one.size), Instant::now()));
    json!({"name":one.name,"bytes":one.bytes,"size":one.size,"left":left,
        "stops":ours && one.bytes.is_some()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_says_its_time_once_it_ran_a_while_and_by_what_came_lately() {
        let (mut speed, start) = (Speed::default(), Instant::now());
        let at = |s| start + Duration::from_secs(s);
        assert_eq!(speed.left("a", (0, 1000), at(0)), None);
        assert_eq!(speed.left("a", (20, 1000), at(2)), None, "too early");
        assert_eq!(speed.left("a", (100, 1000), at(10)), Some(90));
        // Ten times as fast since: the slow beginning is soon forgotten.
        for s in 11..=50 {
            speed.left("a", (100 + (s - 10) * 10, 1000), at(s));
        }
        assert_eq!(speed.left("a", (510, 1000), at(51)), Some(49));
        // Another download, or the same begun anew.
        assert_eq!(speed.left("b", (700, 1000), at(52)), None);
        assert_eq!(speed.left("b", (10, 1000), at(60)), None);
        // Nothing comes: no time.
        assert_eq!(speed.left("b", (10, 1000), at(80)), None);
    }

    #[test]
    fn what_was_asked_for_on_battery_ends_with_the_mains() {
        assert!(on_battery(true, false) && !on_battery(false, false));
        assert!(!on_battery(true, true));
    }

    #[test]
    fn only_a_file_that_fits_is_found_by_an_earlier_search() {
        assert!(fits(&json!({"name":"a"})));
        assert!(!fits(&json!({"name":"a","less":true})) && !fits(&Value::Null));
    }

    #[test]
    fn a_request_begins_a_run_once_and_again_only_while_runs_end_well() {
        let mut next = Next::default();
        assert!(next.due());
        assert!(next.begins(1) && !next.due());
        next.ended(Some(1));
        assert!(!next.due(), "a run that failed begins no other");
        next.ended(Some(0));
        assert!(next.due());
        assert!(!next.begins(0), "nothing left of it");
        let mut runs = 0;
        while runs < 50 && next.begins(1) {
            runs += 1;
            next.ended(Some(0));
        }
        assert_eq!(runs, usize::from(STARTS) - 1);
    }
}
