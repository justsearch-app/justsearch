//! S1/S2/S3: deterministic three-contender course, through Writer::open and Disk.
#![allow(clippy::unwrap_used, clippy::panic, clippy::type_complexity)]
use jsr_store::{
    Error, Kind, Options, Result, Writer,
    disk::{Disk, Entry, Hold, RealDisk, Stats},
    memory::MemoryDisk,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
const NEW: &str = "justsearch-index.new";
struct Watched {
    disk: Arc<dyn Disk>,
    permit: Box<dyn Fn(&str, &str) -> bool + Send + Sync>,
}
impl Watched {
    fn op<T>(&self, call: &str, name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
        if !(self.permit)(call, name) {
            return Err(Error::new(Kind::Io, "verifier process stopped"));
        }
        f()
    }
}
macro_rules! forward { ($($method:ident($($arg:ident: $ty:ty),*) -> $out:ty => $name:expr;)*) => {$(
    fn $method(&self, $($arg: $ty),*) -> Result<$out> {
        self.op(stringify!($method), $name, || self.disk.$method($($arg),*))
    }
)*}; }
impl Disk for Watched {
    forward! {
        prepare() -> () => ""; list() -> Vec<Entry> => "";
        length(n: &str) -> u64 => n; read(n: &str, o: u64, l: usize) -> Vec<u8> => n;
        create(n: &str, b: &[u8]) -> () => n; create_held(n: &str, b: &[u8]) -> Box<dyn Hold> => n;
        append(n: &str, b: &[u8]) -> () => n; link(s: &str, n: &str) -> () => n;
        flush(n: &str) -> () => n; flush_dir() -> () => ""; remove(n: &str) -> () => n;
        lock(n: &str, s: bool) -> Option<Box<dyn Hold>> => n;
    }
    fn stats(&self) -> Result<Stats> {
        self.disk.stats()
    }
}
enum Event {
    Call(String, String, mpsc::Sender<bool>),
    End,
}
struct Actor {
    events: mpsc::Receiver<Event>,
    pending: Option<(String, String, mpsc::Sender<bool>)>,
    handle: Option<thread::JoinHandle<(Result<Writer>, bool)>>,
    ended: bool,
}
impl Actor {
    fn new(disk: Arc<MemoryDisk>) -> Self {
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let dead = Arc::new(AtomicBool::new(false));
            let was_dead = dead.clone();
            let calls = tx.clone();
            let watched = Watched {
                disk,
                permit: Box::new(move |call, name| {
                    if dead.load(Ordering::SeqCst) {
                        return false;
                    }
                    let (reply, answer) = mpsc::channel();
                    calls
                        .send(Event::Call(call.into(), name.into(), reply))
                        .unwrap();
                    let run = answer
                        .recv_timeout(Duration::from_secs(10))
                        .unwrap_or(false);
                    if !run {
                        dead.store(true, Ordering::SeqCst);
                    }
                    run
                }),
            };
            let outcome = Writer::open(Arc::new(watched), Options::small()).and_then(|mut w| {
                w.put(b"winner", b"value")?;
                w.commit()?;
                Ok(w)
            });
            tx.send(Event::End).unwrap();
            (outcome, was_dead.load(Ordering::SeqCst))
        });
        Self {
            events: rx,
            pending: None,
            handle: Some(handle),
            ended: false,
        }
    }
    fn next(&mut self) -> Option<(String, String)> {
        if self.ended {
            return None;
        }
        if self.pending.is_none() {
            match self.events.recv_timeout(Duration::from_secs(10)).unwrap() {
                Event::Call(c, n, r) => self.pending = Some((c, n, r)),
                Event::End => {
                    self.ended = true;
                    return None;
                }
            }
        }
        let (c, n, _) = self.pending.as_ref().unwrap();
        Some((c.clone(), n.clone()))
    }
    fn run(&mut self) {
        let (c, n, reply) = self.pending.take().unwrap();
        eprintln!("run {c} {n}");
        reply.send(true).unwrap();
    }
    fn until(&mut self, call: &str, name: &str) -> bool {
        for _ in 0..200 {
            let Some(got) = self.next() else {
                return false;
            };
            if got == (call.into(), name.into()) {
                return true;
            }
            self.run();
        }
        panic!("requested call not reached: {call} {name}");
    }
    fn finish(&mut self) -> (Result<Writer>, bool) {
        while self.next().is_some() {
            self.run();
        }
        self.handle.take().unwrap().join().unwrap()
    }
    fn die(&mut self) {
        assert!(self.next().is_some());
        self.pending.take().unwrap().2.send(false).unwrap();
        let (r, dead) = self.finish();
        assert!(dead && r.is_err());
    }
}
fn later(d: &MemoryDisk, preserve_winner: bool) {
    let count = d.crash_states().unwrap();
    assert!(count <= 4096, "unexpectedly large course: {count}");
    for state in std::iter::once(None).chain((0..count).map(Some)) {
        let disk = Arc::new(d.fork().unwrap());
        if let Some(state) = state {
            disk.crash_state(state).unwrap();
        }
        let mut w = Writer::open(disk.clone(), Options::small())
            .unwrap_or_else(|e| panic!("state {state:?}: {e}"));
        if preserve_winner {
            assert_eq!(w.reader().get(b"winner").unwrap(), Some(b"value".to_vec()));
        }
        w.put(b"later", b"committed").unwrap();
        w.commit().unwrap();
        assert_eq!(
            w.reader().get(b"later").unwrap(),
            Some(b"committed".to_vec())
        );
        w.reader().check().unwrap();
    }
    eprintln!("later writer committed and checked in {} states", count + 1);
}
#[test]
fn s1_three_writers_cleanup_between_lock_and_remove() {
    let d = Arc::new(MemoryDisk::new());
    // Creator has not published the marker. Stale inspector sees only NEW.
    let mut creator = Actor::new(d.clone());
    creator.until("link", "justsearch-index");
    let mut stale = Actor::new(d.clone());
    let pending_lock = stale.until("lock", NEW);
    creator.run();
    assert!(creator.until("flush_dir", ""));
    creator.die();
    // If the candidate refuses earlier, accept Locked and still exercise the third writer.
    // If it acquires admission early, permit that contender to win instead.
    if pending_lock {
        stale.run();
        stale.until("remove", NEW);
    }
    let mut winner = Actor::new(d.clone());
    let (r, dead) = winner.finish();
    assert!(!dead);
    let (refused, dead) = stale.finish();
    assert!(!dead);
    let kinds: Vec<_> = [&r, &refused]
        .into_iter()
        .filter_map(|r| r.as_ref().err().map(|e| e.kind))
        .collect();
    let winners = usize::from(r.is_ok()) + usize::from(refused.is_ok());
    drop(refused);
    drop(r);
    // Do not let a refusal assertion hide recovery evidence.
    later(&d, true);
    assert_eq!(
        winners, 1,
        "exactly one live contender must open and commit"
    );
    assert!(
        kinds.iter().all(|k| *k == Kind::Locked),
        "refusals must be locked, got {kinds:?}"
    );
}
#[test]
fn s2_three_and_four_writers_no_death_exclusion_progress() {
    for count in [3, 4] {
        let d = Arc::new(MemoryDisk::new());
        let mut actors: Vec<_> = (0..count).map(|_| Actor::new(d.clone())).collect();
        // All inspect the same empty folder before any creation.
        for a in &mut actors {
            a.until("create_held", NEW);
        }
        let mut outcomes = Vec::new();
        for a in &mut actors {
            let (r, dead) = a.finish();
            assert!(!dead);
            outcomes.push(r);
        }
        assert_eq!(outcomes.iter().filter(|r| r.is_ok()).count(), 1);
        for r in &outcomes {
            if let Err(e) = r {
                assert_eq!(e.kind, Kind::Locked);
            }
        }
        drop(outcomes);
        later(&d, true);
    }
}

// Real processes use the same per-call gate; a killed helper exits without unwinding.
#[test]
fn s3_process_helper() {
    use std::io::{BufRead, Write};
    let Some(root) = std::env::var_os("VCHECK_REAL_ROOT") else {
        return;
    };
    let watched = Watched {
        disk: Arc::new(RealDisk::new(root)),
        permit: Box::new(|c, n| {
            println!("VCALL {c} {n}");
            std::io::stdout().flush().unwrap();
            let mut line = String::new();
            std::io::stdin().lock().read_line(&mut line).unwrap();
            if line.trim() != "run" {
                std::process::exit(99);
            }
            true
        }),
    };
    let mut result = Writer::open(Arc::new(watched), Options::small());
    if let Ok(w) = &mut result {
        w.put(b"process", b"commit").unwrap();
        w.commit().unwrap();
    }
    println!(
        "VEND {}",
        result.as_ref().err().map_or("open", |e| e.kind.word())
    );
    std::io::stdout().flush().unwrap();
    // Keep the returned writer alive until its parent releases or kills it.
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).unwrap();
}
#[test]
fn s3_real_three_processes_and_later_commit() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    };
    struct Process {
        child: Child,
        input: ChildStdin,
        output: BufReader<ChildStdout>,
        pending: Option<String>,
    }
    impl Process {
        fn new(root: &std::path::Path) -> Self {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "s3_process_helper", "--nocapture"])
                .env("VCHECK_REAL_ROOT", root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap();
            Self {
                input: child.stdin.take().unwrap(),
                output: BufReader::new(child.stdout.take().unwrap()),
                child,
                pending: None,
            }
        }
        fn next(&mut self) -> String {
            if let Some(p) = &self.pending {
                return p.clone();
            }
            loop {
                let mut line = String::new();
                assert!(self.output.read_line(&mut line).unwrap() > 0, "child EOF");
                // Windows: the test harness may put its own text before the line.
                if let Some(at) = line.find("VCALL ").or_else(|| line.find("VEND ")) {
                    self.pending = Some(line[at..].trim_end().into());
                    return self.pending.clone().unwrap();
                }
            }
        }
        fn run(&mut self) {
            eprintln!("pid {} {}", self.child.id(), self.pending.take().unwrap());
            writeln!(self.input, "run").unwrap();
            self.input.flush().unwrap();
        }
        fn until(&mut self, call: &str) -> bool {
            for _ in 0..200 {
                if self.next() == call {
                    return true;
                }
                if self.next().starts_with("VEND ") {
                    return false;
                }
                self.run();
            }
            panic!("unreached {call}");
        }
        fn finish(&mut self) -> String {
            for _ in 0..300 {
                let p = self.next();
                if p.starts_with("VEND ") {
                    return p;
                }
                self.run();
            }
            panic!("no outcome");
        }
    }
    impl Drop for Process {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
    let root = std::env::temp_dir().join(format!("vcheck-process-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let outcome = std::panic::catch_unwind(|| {
        let empty = root.join("no-death");
        std::fs::create_dir(&empty).unwrap();
        let mut live: Vec<_> = (0..3).map(|_| Process::new(&empty)).collect();
        for p in &mut live {
            p.until("VCALL create_held justsearch-index.new");
        }
        let results: Vec<_> = live.iter_mut().map(|p| p.finish()).collect();
        assert!(
            results
                .iter()
                .all(|r| r == "VEND open" || r == "VEND locked")
        );
        assert_eq!(
            results.iter().filter(|r| r.as_str() == "VEND open").count(),
            1
        );
        drop(live);
        let mut reopened = Writer::open(Arc::new(RealDisk::new(&empty)), Options::small()).unwrap();
        assert_eq!(
            reopened.reader().get(b"process").unwrap(),
            Some(b"commit".to_vec())
        );
        reopened.put(b"later", b"ok").unwrap();
        reopened.commit().unwrap();
        reopened.reader().check().unwrap();
        drop(reopened);
        eprintln!(
            "real no-death: three processes, one writer, locked refusals; later commit/check passed"
        );
        let root = root.join("interrupted");
        std::fs::create_dir(&root).unwrap();
        let mut creator = Process::new(&root);
        creator.until("VCALL link justsearch-index");
        let mut stale = Process::new(&root);
        let pending_lock = stale.until("VCALL lock justsearch-index.new");
        creator.run();
        creator.until("VCALL flush_dir");
        creator.child.kill().unwrap();
        creator.child.wait().unwrap();
        if pending_lock {
            stale.run();
            stale.until("VCALL remove justsearch-index.new");
        }
        let mut winner = Process::new(&root);
        let result = winner.finish();
        let refusal = stale.finish();
        drop(winner);
        drop(stale);
        drop(creator);
        let disk = Arc::new(RealDisk::new(&root));
        let mut later = Writer::open(disk, Options::small()).unwrap();
        assert_eq!(
            later.reader().get(b"process").unwrap(),
            Some(b"commit".to_vec())
        );
        later.put(b"later", b"ok").unwrap();
        later.commit().unwrap();
        later.reader().check().unwrap();
        assert!(
            [&result, &refusal]
                .iter()
                .all(|r| r.as_str() == "VEND locked" || r.as_str() == "VEND open"),
            "refusals must be locked: {result}; {refusal}"
        );
        assert_eq!(
            [&result, &refusal]
                .iter()
                .filter(|r| r.as_str() == "VEND open")
                .count(),
            1,
            "real writer exclusion and progress"
        );
    });
    std::fs::remove_dir_all(&root).unwrap();
    if let Err(e) = outcome {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn s2_deaths_at_each_creation_and_commit_call_all_crash_states() {
    let probe = Arc::new(MemoryDisk::new());
    let mut w = Writer::open(probe.clone(), Options::small()).unwrap();
    w.put(b"winner", b"value").unwrap();
    w.commit().unwrap();
    drop(w);
    let calls = probe.trace().unwrap().len();
    for stop in 0..calls {
        let d = Arc::new(MemoryDisk::new());
        let mut creator = Actor::new(d.clone());
        for _ in 0..stop {
            assert!(creator.next().is_some());
            creator.run();
        }
        // Two other processes die after observing the current folder. Neither runs a
        // changing call. Thus all unsaved states of the interrupted creator survive.
        for _ in 0..2 {
            let mut a = Actor::new(d.clone());
            assert!(a.next().is_some());
            a.run();
            a.die();
        }
        creator.die();
        later(&d, false);
    }
    eprintln!("three-contender death courses={calls}");
}
