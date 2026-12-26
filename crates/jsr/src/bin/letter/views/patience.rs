//! Too slow is a passing reason: a busy computer needs longer for the same page. What took too
//! long is asked for again by itself, with more time, for as long as somebody still looks at it.
//! The time stays a limit, and so does the number of tries for one file.
use super::{PAGE_MS, RESTARTS};

/// More tries for the same thing, each with twice the time.
const AGAIN: u32 = 2;

/// How often a helper ended over one file, and whether it ever only took too long.
#[derive(Default)]
pub struct Tries {
    ended: u32,
    slow: bool,
}

impl Tries {
    /// No helper is started for this file any more; whether it was because of the time.
    pub fn over(&self) -> Option<bool> {
        (self.ended > RESTARTS).then_some(self.slow)
    }

    /// It ended over the thing itself: that is not asked for again.
    pub fn died(&mut self) {
        self.ended += 1;
    }

    /// It took too long. How long it may take now, or nothing when it is enough: after `times`
    /// more tries, with nobody looking, and for a file that had all its helpers.
    pub fn late(&mut self, times: &mut u32, looked_at: bool) -> Option<u64> {
        self.ended += 1;
        self.slow = true;
        let enough = *times >= AGAIN && !jsr_engine::plant("desktop-slow-page-for-ever")
            || jsr_engine::plant("desktop-slow-page-given-up");
        if enough
            || self.over().is_some()
            || !looked_at && !jsr_engine::plant("desktop-slow-page-unseen")
        {
            return None;
        }
        *times += 1;
        Some(PAGE_MS << (*times).min(AGAIN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_took_too_long_is_tried_twice_more_with_more_time() {
        let (mut tries, mut times) = (Tries::default(), 0);
        let given: Vec<_> = (0..3).map(|_| tries.late(&mut times, true)).collect();
        assert_eq!(given, [Some(2 * PAGE_MS), Some(4 * PAGE_MS), None]);
        assert_eq!(tries.over(), None, "the other pages come all the same");
    }

    #[test]
    fn a_slow_page_nobody_looks_at_is_left_alone() {
        assert_eq!(Tries::default().late(&mut 0, false), None);
    }

    #[test]
    fn a_file_has_only_so_many_helpers_and_the_reason_is_kept() {
        let mut tries = Tries::default();
        let more = (0..100).map_while(|_| tries.late(&mut 0, true)).count();
        assert_eq!((more as u32, tries.over()), (RESTARTS, Some(true)));
        let mut broken = Tries::default();
        (0..=RESTARTS).for_each(|_| broken.died());
        assert_eq!(broken.over(), Some(false));
    }
}
