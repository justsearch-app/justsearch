// G2's allocation and real-disk observer probe. Built only by slow/run.sh in its work folder.
use jsr_store::{Options, Reader, Result, Writer, disk::RealDisk};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};
mod real_disk;
use real_disk::Observed;
#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);
fn record() -> Vec<u8> {
    jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [7; 32],
            kind: "other",
            form: 1,
            given: b"given",
            maker: b"maker",
            bounds: b"bounds",
        },
        &[jsr_record::Part {
            name: "alpha",
            bytes: b"data",
        }],
    )
    .unwrap()
}
fn options(spec: &str) -> Options {
    let mut o = Options::default();
    for pair in spec.split(',').filter(|x| !x.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap();
        let v: u64 = v.parse().unwrap();
        match k {
            "block_bytes" => o.block_bytes = v as usize,
            "run_fanout" => o.run_fanout = v as usize,
            "record_file_bytes" => o.record_file_bytes = v as usize,
            "rewrite_dead_bytes" => o.rewrite_dead_bytes = v,
            "upkeep_bytes" => o.upkeep_bytes = v,
            "max_item_bytes" => o.max_item_bytes = v as usize,
            "max_file_bytes" => o.max_file_bytes = v,
            "max_manifest_bytes" => o.max_manifest_bytes = v as usize,
            "max_index_bytes" => o.max_index_bytes = v as usize,
            "max_files" => o.max_files = v as usize,
            "open_attempts" => o.open_attempts = v as usize,
            _ => panic!("unknown option"),
        }
    }
    o
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cmd = &a[1];
    let root = PathBuf::from(&a[2]);
    if cmd == "fixture" {
        std::fs::create_dir_all(&root).unwrap();
        let mut w = Writer::open(Arc::new(RealDisk::new(&root)), Options::default()).unwrap();
        w.put(b"key", b"value").unwrap();
        w.add_record(&record()).unwrap();
        w.add_piece("p", &[42; 224]).unwrap();
        w.commit().unwrap();
        println!("fixture ok");
        return;
    }
    let o = options(&a[3]);
    let d = Arc::new(Observed::new(root));
    let rec = record();
    let key = jsr_record::Record::read(&rec, 4096, None)
        .unwrap()
        .key
        .to_vec();
    ALLOCATOR
        .set_limit(ALLOCATOR.allocated() + 1024 * 1024)
        .unwrap();
    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
        if cmd == "writer" {
            return Writer::open(d.clone(), o).map(drop);
        }
        let r = Reader::open(d.clone(), o)?;
        match cmd.as_str() {
            "reader" => Ok(()),
            "full" => r.check(),
            "get" => r.get(b"key").map(drop),
            "range" => r.range(None, None, 100).map(drop),
            "record" => r.record(&key).map(drop),
            "records" => r.record_keys(b"").map(drop),
            "piece0" => r.piece("p", 0, 0).map(drop),
            "piece" => r.piece("p", 0, 1).map(drop),
            "piece-tail" => r.piece("p", 223, 1).map(drop),
            _ => panic!("unknown command"),
        }
    }));
    ALLOCATOR.set_limit(usize::MAX).unwrap();
    let outcome = match answer {
        Ok(Ok(())) => "ok".to_string(),
        Ok(Err(e)) => format!("{}:{}", e.kind.word(), e.message),
        Err(_) => "panic".into(),
    };
    println!(
        "{}|calls={}|bad={}|peak={}",
        outcome,
        d.calls.load(Ordering::Relaxed),
        d.bad.load(Ordering::Relaxed),
        ALLOCATOR.max_allocated()
    );
}
