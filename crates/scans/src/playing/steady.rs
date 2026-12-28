//! Pictures and sound at the times a file gives them, made into what is played: always as many
//! pictures a second, and sound that keeps its time. Only sums, no system: tested anywhere.
use super::{PICTURES, RATE};

/// The parts of a second in which a file says when something is due.
pub const UNITS: i64 = 10_000_000;

/// Always `PICTURES` a second from a file with any number of them: what is seen at each moment.
pub struct Steady<T> {
    from: i64,
    given: i64,
    now: Option<(i64, T)>,
}
/// Files round the time of a picture. One that is due this much later counts as due.
const NEAR: i64 = UNITS / PICTURES as i64 / 3;
/// A picture stands no longer than a day, whatever the file says.
const LONGEST: i64 = 24 * 3600 * UNITS;
impl<T> Steady<T> {
    pub fn new(second: f64) -> Self {
        Self {
            from: units(second),
            given: 0,
            now: None,
        }
    }

    /// A picture that is seen from `at` on. How often the one before it is seen until then, and it.
    pub fn next(&mut self, at: i64, picture: T) -> (usize, Option<T>) {
        let at = at.clamp(0, self.from + LONGEST);
        let mut many = 0;
        // Nothing stands before the first one: then the first one is seen that long.
        if let Some((since, _)) = self.now {
            // In step with the file, or every rounded time would drop one here and double one there.
            if self.given == 0 && at > self.from && self.from - since <= UNITS / 30 {
                self.from = self.from.min(since);
            }
            let left = i128::from(at - NEAR - self.from) * i128::from(PICTURES);
            let due = (left + i128::from(UNITS) - 1).div_euclid(i128::from(UNITS)) as i64;
            many = (due - self.given).max(0);
            self.given += many;
        }
        (
            many as usize,
            self.now.replace((at, picture)).map(|(_, one)| one),
        )
    }

    /// The last one is seen once more.
    pub fn end(self) -> Option<T> {
        self.now.map(|(_, one)| one)
    }
}

/// So many empty pictures are left out at the start.
const EMPTY: usize = 4;
/// The pictures after a jump, without the empty ones that some decoders hand out before the first
/// real one. A film that is empty there is still seen, for one of them comes after.
pub fn after_a_jump<T>(
    mut all: impl Iterator<Item = (i64, T)>,
    empty: impl Fn(&T) -> bool,
) -> impl Iterator<Item = (i64, T)> {
    let (mut left, mut last) = (EMPTY, None);
    std::iter::from_fn(move || {
        loop {
            match all.next() {
                Some(one) if left > 0 && empty(&one.1) => {
                    left -= 1;
                    last = Some(one);
                }
                Some(one) => {
                    (left, last) = (0, None);
                    return Some(one);
                }
                None => return last.take(),
            }
        }
    })
}

pub fn units(second: f64) -> i64 {
    (second.clamp(0., 1e9) * UNITS as f64) as i64
}

/// Sound from a second on, each piece at its time.
pub struct Timed {
    from: i64,
    /// Samples given out so far, both ears as one.
    given: i64,
}
/// A gap shorter than this is only how a file counts.
const SLACK: i64 = RATE as i64 / 25;
/// Silence is given out in one piece up to an hour; more than that a file only claims.
const SILENCE: i64 = RATE as i64 * 3600;
impl Timed {
    pub fn new(second: f64) -> Self {
        Self {
            from: units(second),
            given: 0,
        }
    }

    /// How many bytes of silence come first, and what of the piece is still to be heard.
    pub fn next<'a>(&mut self, at: i64, piece: &'a [u8]) -> (usize, &'a [u8]) {
        let due = i128::from(at.saturating_sub(self.from)) * i128::from(RATE) / i128::from(UNITS);
        let late = due as i64 - self.given;
        let piece = &piece[..piece.len() / 4 * 4];
        let (silence, piece) = if late > SLACK {
            (late.min(SILENCE), piece)
        } else if late < -SLACK {
            let less = usize::try_from(-late).unwrap_or(usize::MAX / 8) * 4;
            (0, piece.get(less..).unwrap_or(&[]))
        } else {
            (0, piece)
        };
        self.given += silence + piece.len() as i64 / 4;
        (silence as usize * 4, piece)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_picture_after_a_jump_is_not_the_first_one_seen() {
        let run = |film: &[u8]| {
            let all = film.iter().enumerate().map(|(at, one)| (at as i64, *one));
            after_a_jump(all, |one| *one == 0)
                .map(|(_, one)| one)
                .collect::<Vec<_>>()
        };
        assert_eq!(run(&[0, 0, 1, 2]), [1, 2]);
        // Later ones belong to the film, and a film that is empty all through is still one.
        assert_eq!(run(&[1, 0, 2, 0]), [1, 0, 2, 0]);
        assert_eq!(run(&[0, 0]), [0]);
        assert_eq!(run(&[0; 7]), [0; 3]);
        assert!(run(&[]).is_empty());
    }

    #[test]
    fn many_or_few_pictures_become_thirty_a_second() {
        let run = |each: f64, count: i64, from: f64| {
            let mut steady = Steady::new(from);
            let mut seen = Vec::new();
            for n in 0..count {
                let (many, one) = steady.next((n as f64 * each * UNITS as f64) as i64, n);
                seen.extend(std::iter::repeat_n(one, many));
            }
            seen.push(steady.end());
            seen.into_iter().flatten().collect::<Vec<_>>()
        };
        assert_eq!(run(1. / 30., 5, 0.), [0, 1, 2, 3, 4]);
        assert_eq!(run(1. / 60., 9, 0.), [0, 2, 4, 6, 8]);
        assert_eq!(run(0.1, 3, 0.), [0, 0, 0, 1, 1, 1, 2]);
        // From half a second on: what stands there, not what came before.
        assert_eq!(run(0.1, 7, 0.55)[..3], [5, 5, 6]);
        // Times rounded to thousandths of a second, from anywhere on: none is lost, none is doubled.
        for from in 0..100 {
            let mut steady = Steady::new(f64::from(from) / 1000.);
            let many: Vec<_> = (0..60)
                .map(|n| {
                    steady
                        .next(units(f64::from(n) / 30.) / 10_000 * 10_000, n)
                        .0
                })
                .skip_while(|&many| many == 0)
                .collect();
            assert!(
                many.len() > 50 && many.iter().all(|&many| many == 1),
                "{from} {many:?}"
            );
        }
        let mut steady = Steady::new(1.);
        steady.next(i64::MIN, ());
        assert_eq!(steady.next(i64::MAX, ()).0, 24 * 3600 * PICTURES as usize);
    }

    #[test]
    fn sound_keeps_its_time() {
        let second = [1u8; 4 * RATE as usize];
        let mut timed = Timed::new(2.);
        // It begins before the place asked for.
        let (silence, heard) = timed.next(units(1.5), &second);
        assert_eq!((silence, heard.len()), (0, second.len() / 2));
        assert_eq!(timed.next(units(2.5), &second).0, 0);
        // A second is missing.
        assert_eq!(timed.next(units(4.5), &second).0, second.len());
        assert_eq!(timed.next(units(4.6), &second[..8]), (0, &[][..]));
        assert_eq!(Timed::new(0.).next(i64::MAX, &[]).0, SILENCE as usize * 4);
        assert_eq!(Timed::new(1e9).next(i64::MIN, &second[..4]).1.len(), 0);
    }
}
