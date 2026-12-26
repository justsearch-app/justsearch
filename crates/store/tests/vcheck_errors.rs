//! S4: errors around recovery of an interrupted first creation retain their kind.
#![allow(clippy::unwrap_used)]
use jsr_store::{
    Error, Kind, Options, Result, Writer,
    disk::{Disk, Entry, Hold, Stats},
    memory::{Fault, MemoryDisk},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
struct Injected {
    disk: Arc<MemoryDisk>,
    target: &'static str,
    name: &'static str,
    kind: Kind,
    hit: AtomicBool,
}
impl Injected {
    fn op<T>(&self, call: &str, name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
        if call == self.target && name == self.name && !self.hit.swap(true, Ordering::SeqCst) {
            return Err(Error::new(
                self.kind,
                format!("verifier injected {call} {name}"),
            ));
        }
        f()
    }
}
macro_rules! forward { ($($method:ident($($arg:ident: $ty:ty),*) -> $out:ty => $name:expr;)*) => {$(
    fn $method(&self, $($arg: $ty),*) -> Result<$out> {
        self.op(stringify!($method), $name, || self.disk.$method($($arg),*))
    }
)*}; }
impl Disk for Injected {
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

#[test]
fn s4_interrupted_creation_preserves_nonabsence_errors() {
    let probe = Arc::new(MemoryDisk::new());
    drop(Writer::open(probe.clone(), Options::small()).unwrap());
    let link = probe
        .trace()
        .unwrap()
        .iter()
        .position(|x| *x == "link")
        .unwrap();
    let base = Arc::new(MemoryDisk::new());
    base.arm(link, Fault::Stop).unwrap();
    assert!(Writer::open(base.clone(), Options::small()).is_err());
    let mut checked = 0;
    for (call, name) in [
        ("lock", "justsearch-index.new"),
        ("remove", "justsearch-index.new"),
        ("flush_dir", ""),
        ("create_held", "justsearch-index.new"),
        ("flush", "justsearch-index.new"),
        ("link", "justsearch-index"),
    ] {
        for kind in [Kind::Io, Kind::Full, Kind::Damaged] {
            let d = Arc::new(Injected {
                disk: Arc::new(base.fork().unwrap()),
                target: call,
                name,
                kind,
                hit: AtomicBool::new(false),
            });
            let result = Writer::open(d.clone(), Options::small());
            assert!(
                d.hit.load(Ordering::SeqCst),
                "target not reached: {call} {name}"
            );
            let e = result.err().unwrap();
            assert_eq!(e.kind, kind, "{call} {name}");
            assert!(
                e.message.contains("verifier injected"),
                "replaced injected error: {e}"
            );
            checked += 1;
        }
    }
    eprintln!("error-preservation targets={checked}");
}
#[test]
fn s4_memory_faults_in_interrupted_creation() {
    let p = Arc::new(MemoryDisk::new());
    drop(Writer::open(p.clone(), Options::small()).unwrap());
    let link = p
        .trace()
        .unwrap()
        .iter()
        .position(|x| *x == "link")
        .unwrap();
    let b = Arc::new(MemoryDisk::new());
    b.arm(link, Fault::Stop).unwrap();
    assert!(Writer::open(b.clone(), Options::small()).is_err());
    let p = Arc::new(b.fork().unwrap());
    drop(Writer::open(p.clone(), Options::small()).unwrap());
    let mut count = 0;
    for (at, call) in p.trace().unwrap().iter().enumerate() {
        for (fault, kind, applies) in [
            (Fault::Write, Kind::Io, matches!(*call, "create" | "append")),
            (
                Fault::Full,
                Kind::Full,
                matches!(*call, "create" | "append" | "link"),
            ),
            (
                Fault::Flush,
                Kind::Io,
                matches!(*call, "flush" | "flush-dir"),
            ),
        ] {
            if !applies {
                continue;
            }
            let d = Arc::new(b.fork().unwrap());
            d.arm(at, fault).unwrap();
            assert_eq!(
                Writer::open(d, Options::small()).err().map(|e| e.kind),
                Some(kind),
                "at={at} {call} {fault:?}"
            );
            count += 1;
        }
    }
    assert!(count > 0);
    eprintln!("real MemoryDisk injected-fault courses={count}");
}
