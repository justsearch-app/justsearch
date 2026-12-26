//! A net under the page. Limits keep files that are known to be heavy from being drawn; this is for
//! those nobody thought of. While something is drawn the page is asked for a sign of life once a
//! second. When none comes although the page works on and on, or when it takes more memory than any
//! ordinary file needs, it is ended and starts again, as after a crash.
use std::time::{Duration, Instant};

/// How often it is looked at, and only while something is drawn or the page has gone silent.
const TURN: Duration = Duration::from_secs(1);
/// Without an answer for so long, and at work all of that time. Ordinary files keep the page for
/// two seconds at most. On a busy computer the page gets less time to work, so it is given longer.
const SILENT: Duration = Duration::from_secs(6);
/// Without an answer for so long, whatever it does: it waits for something that never comes, or
/// for memory that is written to the disk.
const LOST: Duration = Duration::from_secs(40);
/// The same where the work of the page can't be told.
const UNTOLD: Duration = Duration::from_secs(15);
/// The last of a picture is painted after the page has said that it stands.
const AFTER: Duration = Duration::from_secs(3);

/// Memory that still grows by so much from one look to the next: something is still being drawn,
/// whatever the page says.
const GROWS: u64 = 64 << 20;
/// Taking things on for the page can keep this program from looking for so long. A page without an
/// answer that would be over the limit by then is ended at once.
const LATE: u32 = 6;
/// Whoever looks only after so long was asleep with the whole computer, or held up itself: what the
/// page did meanwhile can't be told, so its time starts anew.
const AWAY: Duration = Duration::from_secs(10);

/// What the page has used: time to work since it started, and memory now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Used {
    pub worked: Duration,
    pub memory: u64,
    /// Memory of the program itself, which keeps things for the page.
    pub own: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Wait,
    Ask,
    End,
}

/// The most memory for the page: a quarter of the computer's. Large files shown side by side need
/// half a gigabyte.
pub(super) fn most(computer: Option<u64>) -> u64 {
    const GB: u64 = 1 << 30;
    computer.map_or(2 * GB, |all| (all / 4).clamp(3 * GB / 2, 3 * GB))
}

#[derive(Default)]
pub(super) struct Net {
    drawing: bool,
    /// The web view itself has noticed that a key or a click got no answer.
    silent: bool,
    until: Option<Instant>,
    asked: Option<(Instant, Option<Used>)>,
    large: bool,
    /// The least the program itself had since this page began. Only what came on top is given back with it.
    before: Option<u64>,
    had: u64,
    looked: Option<Instant>,
    /// When to look again; `None` while there is nothing to look at.
    pub next: Option<Instant>,
}
impl Net {
    pub fn drawing(&mut self, now: Instant, drawing: bool) {
        self.until = (self.drawing && !drawing).then(|| now + AFTER);
        self.drawing = drawing;
        self.wake(now);
    }
    pub fn silent(&mut self, now: Instant) {
        self.silent = true;
        self.wake(now);
    }
    fn wake(&mut self, now: Instant) {
        if (self.drawing || self.silent) && self.next.is_none() {
            self.next = Some(now);
        }
    }
    /// The page is new: what the old one was asked counts no more.
    pub fn fresh(&mut self) {
        *self = Self::default();
    }
    pub fn look(&mut self, now: Instant, answered: bool, used: Option<Used>, most: u64) -> Step {
        self.next = Some(now + TURN);
        let since = self
            .looked
            .replace(now)
            .map(|last| now.saturating_duration_since(last));
        let away = since.is_some_and(|since| since > AWAY);
        let grown = used.map_or(0, |u| {
            let before = self.before.map_or(u.own, |before| before.min(u.own));
            self.before = Some(before);
            u.own - before
        });
        let grown = if crate::installed::planted("net-forgets-the-program") {
            0
        } else {
            grown
        };
        let all = used.map_or(0, |u| u.memory.saturating_add(grown));
        let had = std::mem::replace(&mut self.had, all);
        let soon = since.map_or(0.0, |since| {
            let more = all.saturating_sub(had) as f64 / since.max(TURN / 4).as_secs_f64();
            all as f64 + more * f64::from(LATE)
        });
        if self.asked.is_some()
            && !answered
            && all > most / 3
            && soon > most as f64
            && !crate::installed::planted("net-waits-for-the-limit")
        {
            return Step::End;
        }
        let grows =
            all > had.saturating_add(GROWS) && !crate::installed::planted("net-rests-too-early");
        let large = all > most && !crate::installed::planted("net-ignores-memory");
        // Twice, so that a moment's peak does not count.
        if large && std::mem::replace(&mut self.large, large) {
            return Step::End;
        }
        self.large = large;
        if away
            && self.asked.is_some()
            && !answered
            && !crate::installed::planted("net-counts-sleep")
        {
            self.asked = Some((now, used));
            return Step::Wait;
        }
        if let Some((since, then)) = self.asked.filter(|_| !answered) {
            let waited = now.saturating_duration_since(since);
            let worked = used
                .zip(then)
                .map(|(now, then)| now.worked.saturating_sub(then.worked));
            let gone = match worked {
                _ if waited >= LOST => true,
                Some(worked) => {
                    waited >= SILENT
                        && (worked >= SILENT
                            || crate::installed::planted("net-ends-a-starved-page"))
                }
                None => waited >= UNTOLD,
            };
            return if gone && !crate::installed::planted("net-lets-it-hang") {
                Step::End
            } else {
                Step::Wait
            };
        }
        // It has answered since: what was noticed is over.
        if self.asked.take().is_some() {
            self.silent = false;
        }
        let after = self.until.is_some_and(|until| now < until);
        let rests = !(self.drawing || self.silent || after || large || grows);
        if rests && !crate::installed::planted("net-never-rests") {
            (self.next, self.looked) = (None, None);
            return Step::Wait;
        }
        self.asked = Some((now, used));
        Step::Ask
    }
}

/// The processes below this one that draw the page, and how long each has worked.
#[cfg(target_os = "linux")]
pub(super) fn pages() -> Vec<(u32, Duration)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let name = entry.file_name();
        if let Some(pid) = name.to_str().and_then(|n| n.parse::<u32>().ok())
            && let Some(one) = process(pid)
        {
            all.push((pid, one));
        }
    }
    let own = std::process::id();
    let below = |mut pid: u32| {
        for _ in 0..8 {
            match all.iter().find(|(p, _)| *p == pid) {
                Some((_, one)) if one.parent == own => return true,
                Some((_, one)) => pid = one.parent,
                None => return false,
            }
        }
        false
    };
    let found = all.iter().filter(|(pid, one)| one.page && below(*pid));
    found.map(|(pid, one)| (*pid, one.worked)).collect()
}
#[cfg(target_os = "linux")]
fn process(pid: u32) -> Option<Told> {
    told(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}
#[cfg(target_os = "linux")]
pub(super) fn worked(pid: u32) -> Option<Duration> {
    process(pid).filter(|one| one.page).map(|one| one.worked)
}
/// Of all that belongs to the page.
#[cfg(target_os = "linux")]
pub(super) fn used() -> Option<Used> {
    let pages = pages();
    (!pages.is_empty()).then(|| Used {
        worked: pages.iter().map(|(_, worked)| *worked).sum(),
        memory: pages.iter().map(|(pid, _)| memory(*pid)).sum(),
        own: memory(std::process::id()),
    })
}
#[cfg(target_os = "linux")]
fn memory(pid: u32) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status")).map_or(0, |status| held(&status))
}
#[cfg(target_os = "linux")]
struct Told {
    parent: u32,
    page: bool,
    worked: Duration,
}
/// One line of `/proc/<pid>/stat`. The name may hold anything, also brackets and spaces.
#[cfg(target_os = "linux")]
fn told(stat: &str) -> Option<Told> {
    let (name, rest) = stat.split_once('(')?.1.rsplit_once(')')?;
    let rest: Vec<&str> = rest.split_ascii_whitespace().collect();
    let ticks: u64 = rest.get(11)?.parse::<u64>().ok()? + rest.get(12)?.parse::<u64>().ok()?;
    Some(Told {
        parent: rest.get(1)?.parse().ok()?,
        // The kernel keeps fifteen letters of a name.
        page: name.starts_with("WebKitWebProces"),
        // Always counted in hundredths of a second.
        worked: Duration::from_millis(ticks * 10),
    })
}
/// Memory of a process, also what the computer has put on the disk of it, from `/proc/<pid>/status`.
#[cfg(target_os = "linux")]
fn held(status: &str) -> u64 {
    let lines = status.lines();
    lines
        .filter(|l| l.starts_with("VmRSS:") || l.starts_with("VmSwap:"))
        .filter_map(|l| l.split_ascii_whitespace().nth(1)?.parse::<u64>().ok())
        .sum::<u64>()
        * 1024
}
#[cfg(target_os = "linux")]
pub(super) fn computer() -> Option<u64> {
    let all = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = all.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_ascii_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    const MB: u64 = 1 << 20;
    fn s(n: f64) -> Duration {
        Duration::from_secs_f64(n)
    }
    /// How long until the page is ended, when it stops answering at once and works that part of the time.
    fn until(share: Option<f64>, memory: impl Fn(u64) -> u64) -> Option<u64> {
        let (mut net, start) = (Net::default(), Instant::now());
        net.drawing(start, true);
        let used = |n: u64| {
            share.map(|share| Used {
                worked: s(100.0 + n as f64 * share),
                memory: memory(n),
                own: 0,
            })
        };
        for n in 0..200 {
            let now = start + s(n as f64);
            assert_eq!(net.next, Some(now));
            if net.look(now, false, used(n), 2048 * MB) == Step::End {
                return Some(n);
            }
        }
        None
    }
    #[test]
    fn a_page_that_works_on_without_an_answer_is_ended() {
        assert_eq!(until(Some(1.0), |_| 200 * MB), Some(6));
        assert_eq!(until(Some(4.0), |_| 200 * MB), Some(6));
        assert_eq!(until(None, |_| 0), Some(15));
        assert_eq!(until(Some(0.0), |_| 200 * MB), Some(40));
    }
    #[test]
    fn a_busy_computer_gives_the_page_more_time() {
        assert_eq!(until(Some(0.25), |_| 200 * MB), Some(24));
    }
    #[test]
    fn a_page_that_takes_too_much_memory_is_ended_even_if_it_answers() {
        let (mut net, start) = (Net::default(), Instant::now());
        net.drawing(start, true);
        let used = |memory| {
            Some(Used {
                worked: s(1.0),
                memory: memory * MB,
                own: 0,
            })
        };
        let mut look = |n, memory| net.look(start + s(n), true, used(memory), 2048 * MB);
        assert_eq!(look(0.0, 300), Step::Ask);
        assert_eq!(look(1.0, 2500), Step::Ask, "once may be a peak");
        assert_eq!(look(2.0, 900), Step::Ask);
        assert_eq!(look(3.0, 2500), Step::Ask);
        assert_eq!(look(4.0, 2600), Step::End);
    }
    #[test]
    fn what_the_program_itself_takes_on_for_the_page_counts_too() {
        let (mut net, start) = (Net::default(), Instant::now());
        let used = |memory, own| {
            Some(Used {
                worked: s(1.0),
                memory: memory * MB,
                own: own * MB,
            })
        };
        net.drawing(start, true);
        // What it had before is not the page's: ending the page would not give it back.
        for (n, own) in [3000, 3500, 2900, 4200].into_iter().enumerate() {
            let step = net.look(start + s(n as f64), true, used(500, own), 2048 * MB);
            assert_eq!(step, Step::Ask, "{own}");
        }
        assert_eq!(
            net.look(start + s(4.0), true, used(500, 4500), 2048 * MB),
            Step::Ask
        );
        assert_eq!(
            net.look(start + s(5.0), true, used(500, 4600), 2048 * MB),
            Step::End
        );
    }
    #[test]
    fn while_the_memory_still_grows_nobody_rests_and_no_drawing_starts_the_count_anew() {
        let (mut net, start) = (Net::default(), Instant::now());
        let used = |own: u64| {
            Some(Used {
                worked: s(1.0),
                memory: 300 * MB,
                own: own * MB,
            })
        };
        net.drawing(start, true);
        assert_eq!(net.look(start, true, used(200), 2048 * MB), Step::Ask);
        net.drawing(start + s(1.0), false);
        for n in 1..=4 {
            let step = net.look(start + s(n as f64), true, used(200 + n * 300), 2048 * MB);
            assert_eq!(step, Step::Ask);
        }
        assert_eq!(
            net.look(start + s(5.0), true, used(1410), 2048 * MB),
            Step::Wait
        );
        assert_eq!(net.next, None);
        net.drawing(start + s(60.0), true);
        assert_eq!(
            net.look(start + s(60.0), true, used(2100), 2048 * MB),
            Step::Ask
        );
        assert_eq!(
            net.look(start + s(61.0), true, used(2110), 2048 * MB),
            Step::End
        );
    }
    #[test]
    fn a_silent_page_that_soon_takes_too_much_is_ended_before_it_does() {
        let look = |answered, first: u64, then: u64| {
            let (mut net, start) = (Net::default(), Instant::now());
            net.drawing(start, true);
            let used = |own: u64| {
                Some(Used {
                    worked: s(1.0),
                    memory: 200 * MB,
                    own: own * MB,
                })
            };
            net.look(start, true, used(200), 3072 * MB);
            net.look(start + s(1.0), true, used(first), 3072 * MB);
            net.look(start + s(2.0), answered, used(then), 3072 * MB)
        };
        assert_eq!(look(false, 700, 1200), Step::End);
        assert_eq!(look(true, 700, 1200), Step::Ask, "it answers");
        assert_eq!(look(false, 200, 600), Step::Wait, "still little");
        assert_eq!(look(false, 1150, 1200), Step::Wait, "hardly grows");
    }
    #[test]
    fn after_the_computer_slept_the_page_gets_its_whole_time() {
        let (mut net, start) = (Net::default(), Instant::now());
        net.drawing(start, true);
        assert_eq!(net.look(start, false, None, 1), Step::Ask);
        assert_eq!(net.look(start + s(1.0), false, None, 1), Step::Wait);
        assert_eq!(net.look(start + s(9000.0), false, None, 1), Step::Wait);
        let mut now = 9001.0;
        while now < 9100.0 && net.look(start + s(now), false, None, 1) == Step::Wait {
            now += 1.0;
        }
        assert_eq!(now, 9015.0);
    }
    #[test]
    fn nobody_looks_while_nothing_is_drawn() {
        let (mut net, start) = (Net::default(), Instant::now());
        assert_eq!(net.next, None);
        net.drawing(start, true);
        assert_eq!(net.look(start, false, None, 1), Step::Ask);
        net.drawing(start + s(1.0), false);
        assert_eq!(net.look(start + s(1.0), true, None, 1), Step::Ask);
        assert_eq!(net.look(start + s(4.5), true, None, 1), Step::Wait);
        assert_eq!(net.next, None);
        // A click without an answer is enough to look again.
        net.silent(start + s(9.0));
        assert_eq!(net.look(start + s(9.0), false, None, 1), Step::Ask);
        assert_eq!(net.look(start + s(10.0), true, None, 1), Step::Wait);
        assert_eq!(net.next, None);
    }
    #[test]
    fn an_answer_or_a_new_page_starts_the_time_anew() {
        let (mut net, start) = (Net::default(), Instant::now());
        let used = |n: f64| {
            Some(Used {
                worked: s(n),
                memory: 0,
                own: 0,
            })
        };
        net.drawing(start, true);
        assert_eq!(net.look(start, false, used(0.0), 1), Step::Ask);
        assert_eq!(net.look(start + s(5.0), false, used(5.0), 1), Step::Wait);
        assert_eq!(net.look(start + s(5.5), true, used(5.5), 1), Step::Ask);
        assert_eq!(net.look(start + s(9.0), false, used(9.0), 1), Step::Wait);
        net.fresh();
        assert_eq!(net.next, None);
    }
    #[test]
    fn the_limit_follows_the_computer() {
        assert_eq!(most(Some(4096 * MB)), 1536 * MB);
        assert_eq!(most(Some(8192 * MB)), 2048 * MB);
        assert_eq!(most(Some(65536 * MB)), 3072 * MB);
        assert_eq!(most(None), 2048 * MB);
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn what_the_computer_says_of_a_process_is_read() {
        let line = "77 (WebKitWebProces) S 12 77 12 0 -1 4194560 5 0 0 0 150 50 0 0 20 0 9 0 1 1 1";
        let one = told(line).map(|t| (t.parent, t.page, t.worked));
        assert_eq!(one, Some((12, true, s(2.0))));
        let other = told("78 (a) b (c) R 77 1 1 0 0 0 0 0 0 0 1 1 0 0");
        assert_eq!(other.map(|t| (t.parent, t.page)), Some((77, false)));
        assert!(told("79 (short) S 1").is_none());
        assert_eq!(
            held("Name:\tx\nVmRSS:\t 2048 kB\nVmSwap:\t1024 kB\nVmData:\t9 kB"),
            3 * MB
        );
        assert!(computer().is_some_and(|all| all > 100 * MB));
        assert_eq!(used(), None);
    }
}
