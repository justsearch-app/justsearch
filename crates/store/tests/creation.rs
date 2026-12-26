//! C8: two writers open the same empty folder at once. Each runs in a thread of its own, and a
//! gate decides whose disk operation comes next: the first does `i` operations, the second
//! `j`, then the first goes on to its end and the second to its own; either of them may end
//! for good at its pause (a process that dies). For every `i` and `j`: never two writers; no
//! failure other than "locked"; and afterwards, in every state a power loss can leave, a
//! writer opens the folder and finds nothing damaged.
#![allow(clippy::unwrap_used, clippy::unreachable)]
#[path = "support/crashes.rs"]
mod crashes;
use jsr_store::{
    Error, Kind, Options, Result, Writer,
    disk::{Disk, Entry, Hold, Stats},
    memory::MemoryDisk,
};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};

struct Turns {
    /// Whose operations come next, and how many of them.
    phases: Vec<(usize, usize)>,
    ended: [bool; 2],
}
struct Gate {
    turns: Mutex<Turns>,
    moved: Condvar,
}
impl Gate {
    /// Runs one operation of `actor` when it is its turn; no other operation runs meanwhile.
    fn turn<T>(&self, actor: usize, operation: impl FnOnce() -> T) -> T {
        let mut turns = self.turns.lock().unwrap();
        loop {
            while let Some((who, left)) = turns.phases.first().copied() {
                if left > 0 && !turns.ended[who] {
                    break;
                }
                turns.phases.remove(0);
            }
            match turns.phases.first_mut() {
                Some((who, left)) if *who == actor => {
                    *left -= 1;
                    break;
                }
                Some(_) => turns = self.moved.wait(turns).unwrap(),
                None => unreachable!("an operation after the last phase"),
            }
        }
        let result = operation();
        drop(turns);
        self.moved.notify_all();
        result
    }
    fn end(&self, actor: usize) {
        self.turns.lock().unwrap().ended[actor] = true;
        self.moved.notify_all();
    }
}
struct Actor {
    disk: Arc<MemoryDisk>,
    gate: Arc<Gate>,
    id: usize,
    /// The process dies when it asks for an operation after this many.
    dies_after: Option<usize>,
    done: Mutex<usize>,
    dead: AtomicBool,
}
impl Actor {
    fn op<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        let died = || Err(Error::new(Kind::Io, "this process has died"));
        if self.dead.load(Ordering::SeqCst) {
            return died();
        }
        self.gate
            .turn(self.id, || {
                let mut done = self.done.lock().unwrap();
                if self.dies_after.is_some_and(|n| *done >= n) {
                    self.dead.store(true, Ordering::SeqCst);
                    // Its turn is over for good: the other one goes on.
                    return Err(());
                }
                *done += 1;
                Ok(operation())
            })
            .unwrap_or_else(|()| {
                self.gate.end(self.id);
                died()
            })
    }
}
impl Disk for Actor {
    fn prepare(&self) -> Result<()> {
        self.op(|| self.disk.prepare())
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.op(|| self.disk.list())
    }
    fn length(&self, n: &str) -> Result<u64> {
        self.op(|| self.disk.length(n))
    }
    fn read(&self, n: &str, o: u64, l: usize) -> Result<Vec<u8>> {
        self.op(|| self.disk.read(n, o, l))
    }
    fn create(&self, n: &str, b: &[u8]) -> Result<()> {
        self.op(|| self.disk.create(n, b))
    }
    fn create_held(&self, n: &str, b: &[u8]) -> Result<Box<dyn Hold>> {
        self.op(|| self.disk.create_held(n, b))
    }
    fn append(&self, n: &str, b: &[u8]) -> Result<()> {
        self.op(|| self.disk.append(n, b))
    }
    fn link(&self, s: &str, n: &str) -> Result<()> {
        self.op(|| self.disk.link(s, n))
    }
    fn flush(&self, n: &str) -> Result<()> {
        self.op(|| self.disk.flush(n))
    }
    fn flush_dir(&self) -> Result<()> {
        self.op(|| self.disk.flush_dir())
    }
    fn remove(&self, n: &str) -> Result<()> {
        self.op(|| self.disk.remove(n))
    }
    fn lock(&self, n: &str, s: bool) -> Result<Option<Box<dyn Hold>>> {
        self.op(|| self.disk.lock(n, s))
    }
    fn stats(&self) -> Result<Stats> {
        self.disk.stats()
    }
}

/// One course of events; returns how many power-loss states were tried after it.
fn course(i: usize, j: usize, k: usize, l: usize, first_dies: bool, second_dies: bool) -> usize {
    let label =
        format!("i={i} j={j} k={k} l={l} first dies={first_dies} second dies={second_dies}");
    let disk = Arc::new(MemoryDisk::new());
    let gate = Arc::new(Gate {
        turns: Mutex::new(Turns {
            phases: vec![
                (0, i),
                (1, j),
                (0, k),
                (1, l),
                (0, usize::MAX),
                (1, usize::MAX),
            ],
            ended: [false; 2],
        }),
        moved: Condvar::new(),
    });
    let open = |id: usize, dies_after: Option<usize>| {
        let actor = Arc::new(Actor {
            disk: disk.clone(),
            gate: gate.clone(),
            id,
            dies_after,
            done: Mutex::new(0),
            dead: AtomicBool::new(false),
        });
        let result = Writer::open(actor.clone(), Options::small());
        // A writer that is open stays open; only its turn at the disk is over.
        gate.end(id);
        (result, actor)
    };
    let (first, second) = std::thread::scope(|scope| {
        let a = scope.spawn(|| open(0, first_dies.then_some(i.saturating_add(k))));
        let b = scope.spawn(|| open(1, second_dies.then_some(j.saturating_add(l))));
        (a.join().unwrap(), b.join().unwrap())
    });
    let died = [
        first.1.dead.load(Ordering::SeqCst),
        second.1.dead.load(Ordering::SeqCst),
    ];
    let results = [&first.0, &second.0];
    assert!(
        !(results[0].is_ok() && results[1].is_ok()),
        "{label}: two writers at once"
    );
    for (who, result) in results.iter().enumerate() {
        if let Err(e) = result
            && !died[who]
        {
            assert_eq!(
                e.kind,
                Kind::Locked,
                "{label}: writer {who} failed with: {e}"
            );
        }
    }
    if !died[0] && !died[1] {
        assert!(
            results.iter().any(|r| r.is_ok()),
            "{label}: nobody died and nobody became the writer"
        );
    }
    drop((first, second));
    // Afterwards, with and without a power loss: the folder opens and nothing is damaged.
    let mut states = 0;
    for state in std::iter::once(None).chain(crashes::states(&disk, &label).unwrap().map(Some)) {
        states += 1;
        let later = Arc::new(disk.fork().unwrap());
        if let Some(state) = state {
            later.crash_state(state).unwrap();
        }
        let w = Writer::open(later, Options::small());
        assert!(
            w.is_ok(),
            "{label} state {state:?}: a later writer: {:?}",
            w.err()
        );
        let w = w.unwrap();
        assert_eq!(w.commit_number(), 0);
        let check = w.reader().check();
        assert!(check.is_ok(), "{label} state {state:?}: check: {check:?}");
    }
    states
}

#[test]
fn two_writers_at_the_first_creation() {
    // How many disk operations one opening of an empty folder takes.
    let probe = Arc::new(MemoryDisk::new());
    drop(Writer::open(probe.clone(), Options::small()).unwrap());
    let operations = probe.trace().unwrap().len();
    let (mut courses, mut states) = (0, 0);
    // The first writer does i operations, the second j, the first k more, the second l
    // more, then each runs to its end: with k and l the second can finish its opening,
    // cleanup included, between two operations of the first.
    for i in 0..=operations {
        for j in 0..=operations {
            for k in 0..=operations - i {
                for l in [0, 3, 8, usize::MAX] {
                    for (first_dies, second_dies) in
                        [(false, false), (true, false), (false, true), (true, true)]
                    {
                        courses += 1;
                        states += course(i, j, k, l, first_dies, second_dies);
                    }
                }
            }
        }
    }
    eprintln!("first creation: operations={operations} courses={courses} states={states}");
}
