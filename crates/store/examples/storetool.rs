use jsr_store::{
    Error, Kind, Options, Reader, Result, Writer,
    disk::{Disk, NoPin, RealDisk, Stats},
};
use sha2::{Digest, Sha256};
use std::{
    io::{self, BufRead, Write},
    path::Path,
    sync::Arc,
    time::Instant,
};
fn usage(s: &str) -> Error {
    Error::new(Kind::Usage, s)
}
fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return "-".into();
    }
    b.iter().map(|v| format!("{v:02x}")).collect()
}
fn unhex(s: &str) -> Result<Vec<u8>> {
    if s == "-" {
        return Ok(Vec::new());
    }
    if !s.len().is_multiple_of(2)
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(usage("expected lower-case hexadecimal or -"));
    }
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            let s = std::str::from_utf8(c).map_err(|_| usage("hex"))?;
            u8::from_str_radix(s, 16).map_err(|_| usage("hex"))
        })
        .collect()
}
fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    s.parse().map_err(|_| usage("expected unsigned integer"))
}
fn error(e: &Error) {
    println!(
        "error {} {}",
        e.kind.word(),
        e.message.replace(['\r', '\n'], " ")
    );
}
fn print_stats(s: Stats) {
    println!(
        "stats read-bytes={} written-bytes={} flushes={} disk-ops={} largest-read={}",
        s.read_bytes, s.written_bytes, s.flushes, s.disk_ops, s.largest_read
    );
}
fn read_command(r: &Reader, a: &[&str]) -> Result<()> {
    match a {
        ["commit-number"] => println!("commit {}", r.commit_number()),
        ["get", k] => match r.get(&unhex(k)?)? {
            Some(v) => println!("value {}", hex(&v)),
            None => println!("none"),
        },
        ["range", lo, hi] | ["range", lo, hi, _] => {
            let lo = if *lo == "-" { None } else { Some(unhex(lo)?) };
            let hi = if *hi == "-" { None } else { Some(unhex(hi)?) };
            let limit = if a.len() == 4 {
                number(a[3])?
            } else {
                usize::MAX
            };
            let rows = r.range(lo.as_deref(), hi.as_deref(), limit)?;
            for (k, v) in &rows {
                println!("kv {} {}", hex(k), hex(v));
            }
            println!("end {}", rows.len());
        }
        ["rec-get", k] => match r.record(&unhex(k)?)? {
            Some(b) => println!("rec {}", hex(&b)),
            None => println!("none"),
        },
        ["rec-list", prefix] => {
            let keys = r.record_keys(&unhex(prefix)?)?;
            for k in &keys {
                println!("key {}", hex(k));
            }
            println!("end {}", keys.len());
        }
        ["files"] => {
            let files = r.files()?;
            for (role, name, len) in &files {
                println!("file {role} {name} {len}");
            }
            println!("end {}", files.len());
        }
        ["levels"] => {
            let tables = r.levels()?;
            for (level, name, length, entries, deletions, first, last) in &tables {
                println!(
                    "table {level} {name} {length} {entries} {deletions} {} {}",
                    hex(first),
                    hex(last)
                );
            }
            println!("end {}", tables.len());
        }
        ["cache"] => {
            let (bytes, bound, indexes) = r.cache()?;
            println!("cache bytes={bytes} bound={bound} indexes={indexes}");
        }
        ["pieces"] => {
            let pieces = r.pieces()?;
            for (n, l) in &pieces {
                println!("piece {n} {l}");
            }
            println!("end {}", pieces.len());
        }
        ["piece-read", n, o, l] => match r.piece(n, number(o)?, number(l)?)? {
            Some(b) => println!("bytes {}", hex(&b)),
            None => println!("none"),
        },
        ["dump"] => {
            for (k, v) in r.range(None, None, usize::MAX)? {
                println!("kv {} {}", hex(&k), hex(&v));
            }
            for k in r.record_keys(b"")? {
                let bytes = r
                    .record(&k)?
                    .ok_or_else(|| Error::new(Kind::Damaged, "listed record is missing"))?;
                println!("rec {}", hex(&bytes));
            }
            for (n, l) in r.pieces()? {
                let mut sum = Sha256::new();
                let mut offset = 0;
                while offset < l {
                    let len = (l - offset).min(16384) as usize;
                    let b = r
                        .piece(&n, offset, len)?
                        .ok_or_else(|| Error::new(Kind::Damaged, "listed piece is missing"))?;
                    sum.update(&b);
                    offset += len as u64;
                }
                println!("piece {n} {l} {}", hex(&sum.finalize()));
            }
            println!("end {}", r.commit_number());
        }
        ["check"] => {
            r.check()?;
            println!("ok {}", r.commit_number());
        }
        ["stats"] => print_stats(r.stats()?),
        _ => return Err(usage("unknown command or wrong arguments")),
    }
    Ok(())
}
fn writer_command(w: &mut Writer, a: &[&str]) -> Result<()> {
    match a {
        ["put", k, v] => {
            w.put(&unhex(k)?, &unhex(v)?)?;
            println!("ok");
        }
        ["del", k] => {
            w.delete(&unhex(k)?)?;
            println!("ok");
        }
        ["rec-add", b] => {
            w.add_record(&unhex(b)?)?;
            println!("ok");
        }
        ["rec-del", k] => {
            w.remove_record(&unhex(k)?)?;
            println!("ok");
        }
        ["piece-add", n, b] => {
            w.add_piece(n, &unhex(b)?)?;
            println!("ok");
        }
        ["piece-del", n] => {
            w.drop_piece(n)?;
            println!("ok");
        }
        ["commit"] => println!("committed {}", w.commit()?),
        ["upkeep"] => {
            let u = w.upkeep()?;
            println!(
                "upkeep {} more={} step={} from={} inputs={} outputs={} input-bytes={} read-bytes={} written-bytes={} merged-runs={} rewritten-records={}",
                u.commit,
                usize::from(u.more),
                u.step,
                u.from.map_or("-".to_owned(), |level| level.to_string()),
                u.inputs,
                u.outputs,
                u.input_bytes,
                u.read_bytes,
                u.written_bytes,
                u.merged_runs,
                u.rewritten_records
            );
        }
        ["rewrite"] => {
            let u = w.rewrite_table()?;
            println!(
                "rewrite {} more={} step={} inputs={} outputs={} input-bytes={} read-bytes={} written-bytes={}",
                u.commit,
                usize::from(u.more),
                u.step,
                u.inputs,
                u.outputs,
                u.input_bytes,
                u.read_bytes,
                u.written_bytes
            );
        }
        _ => read_command(w.reader(), a)?,
    }
    Ok(())
}
fn path_key(i: usize) -> Vec<u8> {
    let prefix = format!("folder-{:08}/", i / 1000);
    let suffix = format!("/file-{i:012}");
    let length = 40 + i % 81;
    format!(
        "{prefix}{}{suffix}",
        "x".repeat(length - prefix.len() - suffix.len())
    )
    .into_bytes()
}
fn figures(dir: &Path, n: usize, options: Options) -> Result<()> {
    if n == 0 {
        return Err(usage("entries must be positive"));
    }
    let disk = Arc::new(RealDisk::new(dir));
    let mut w = Writer::open(disk.clone(), options.clone())?;
    if w.commit_number() != 0 {
        return Err(usage("figures requires an empty store"));
    }
    let mut commits = Vec::new();
    let mut build_upkeep = Tally::default();
    let mut small_upkeep = Tally::default();
    // The build commits every 10,000 entries and runs upkeep after each commit until none
    // is due, as a caller that commits as it goes does.
    let before = disk.stats()?;
    let start = Instant::now();
    let mut build_commits = 0;
    for i in 0..n {
        w.put(&path_key(i), &[b'v'; 100])?;
        if i % 10_000 == 9_999 || i + 1 == n {
            w.commit()?;
            build_commits += 1;
            drain(&mut w, &mut build_upkeep)?;
        }
    }
    let delta = disk.stats()? - before;
    println!(
        "build entries={n} commits={build_commits} seconds={:.6} read-bytes={} written-bytes={} (upkeep included)",
        start.elapsed().as_secs_f64(),
        delta.read_bytes,
        delta.written_bytes
    );
    let size: u64 = disk.list()?.iter().map(|e| e.length).sum();
    println!("store bytes={size}");
    print_levels(w.reader())?;
    for round in 0..100 {
        let before = disk.stats()?;
        let start = Instant::now();
        for j in 0..10 {
            let i = (round * 997 + j * 37) % n;
            w.put(&path_key(i), &[b'a' + (round % 26) as u8; 100])?;
        }
        w.commit()?;
        commits.push((start.elapsed().as_secs_f64(), disk.stats()? - before));
        drain(&mut w, &mut small_upkeep)?;
    }
    commits.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (label, i) in [("middle", 50), ("slowest", 99)] {
        let (t, s) = commits[i];
        println!(
            "small-commit {label} seconds={t:.6} read-bytes={} written-bytes={}",
            s.read_bytes, s.written_bytes
        );
    }
    let before = disk.stats()?;
    let start = Instant::now();
    let r = Reader::open(disk.clone(), options)?;
    let elapsed = start.elapsed();
    let s = disk.stats()? - before;
    println!(
        "open-reader seconds={:.6} read-bytes={} written-bytes={}",
        elapsed.as_secs_f64(),
        s.read_bytes,
        s.written_bytes
    );
    let before = disk.stats()?;
    let start = Instant::now();
    let value = r.get(&path_key(n / 2))?;
    let elapsed = start.elapsed();
    let s = disk.stats()? - before;
    println!(
        "get seconds={:.6} read-bytes={} written-bytes={} found={}",
        elapsed.as_secs_f64(),
        s.read_bytes,
        s.written_bytes,
        value.is_some()
    );
    let before = disk.stats()?;
    let start = Instant::now();
    let range = r.range(Some(&path_key(n / 2)), None, 1000)?;
    let elapsed = start.elapsed();
    let s = disk.stats()? - before;
    println!(
        "range seconds={:.6} read-bytes={} written-bytes={} count={}",
        elapsed.as_secs_f64(),
        s.read_bytes,
        s.written_bytes,
        range.len()
    );
    let total = build_upkeep.plus(&small_upkeep);
    println!(
        "upkeep steps={} seconds={:.6} read-bytes={} written-bytes={}",
        total.steps, total.seconds, total.read, total.written
    );
    println!(
        "largest-step read-bytes={} written-bytes={}",
        total.largest.0, total.largest.1
    );
    for (label, t) in [("build", &build_upkeep), ("small-commits", &small_upkeep)] {
        println!(
            "upkeep-{label} steps={} seconds={:.6} read-bytes={} written-bytes={} largest-step-read-bytes={} largest-step-written-bytes={}",
            t.steps, t.seconds, t.read, t.written, t.largest.0, t.largest.1
        );
    }
    print_levels(w.reader())?;
    let (bytes, bound, indexes) = w.reader().cache()?;
    println!("cache bytes={bytes} bound={bound} indexes={indexes}");
    print_stats(disk.stats()?);
    Ok(())
}
/// Upkeep run after a phase's commits: steps that did work, time, bytes by the disk's count and
/// the largest single step.
#[derive(Default)]
struct Tally {
    steps: u64,
    seconds: f64,
    read: u64,
    written: u64,
    largest: (u64, u64),
}
impl Tally {
    fn plus(&self, o: &Tally) -> Tally {
        let larger = |a: (u64, u64), b: (u64, u64)| if b.0 + b.1 > a.0 + a.1 { b } else { a };
        Tally {
            steps: self.steps + o.steps,
            seconds: self.seconds + o.seconds,
            read: self.read + o.read,
            written: self.written + o.written,
            largest: larger(self.largest, o.largest),
        }
    }
}
/// Runs upkeep until none is due, counting it in `t`.
fn drain(w: &mut Writer, t: &mut Tally) -> Result<()> {
    loop {
        let start = Instant::now();
        let u = w.upkeep()?;
        t.seconds += start.elapsed().as_secs_f64();
        t.read += u.read_bytes;
        t.written += u.written_bytes;
        if u.step != "none" {
            t.steps += 1;
        }
        if u.read_bytes + u.written_bytes > t.largest.0 + t.largest.1 {
            t.largest = (u.read_bytes, u.written_bytes);
        }
        if !u.more {
            return Ok(());
        }
    }
}
fn print_levels(r: &Reader) -> Result<()> {
    let mut levels: std::collections::BTreeMap<u32, (u64, u64)> = Default::default();
    for (level, _, length, ..) in r.levels()? {
        let entry = levels.entry(level).or_default();
        entry.0 += 1;
        entry.1 += length;
    }
    for (level, (files, bytes)) in levels {
        println!("level {level} files={files} bytes={bytes}");
    }
    Ok(())
}
fn set(options: &mut Options, pair: &str) -> Result<()> {
    let (name, value) = pair
        .split_once('=')
        .ok_or_else(|| usage("expected name=value"))?;
    match name {
        "block-bytes" => options.block_bytes = number(value)?,
        // The one name sets the growth per level and, as before level 0 had an option of
        // its own, how many files level 0 holds; `level0-files` after it sets that alone.
        "run-fanout" => {
            options.run_fanout = number(value)?;
            options.level0_files = options.run_fanout;
        }
        "level0-files" => options.level0_files = number(value)?,
        "table-file-bytes" => options.table_file_bytes = number(value)?,
        "upkeep-bytes" => options.upkeep_bytes = number(value)?,
        "cache-bytes" => options.cache_bytes = number(value)?,
        "record-file-bytes" => options.record_file_bytes = number(value)?,
        "rewrite-dead-bytes" => options.rewrite_dead_bytes = number(value)?,
        _ => return Err(usage("unknown option name")),
    }
    Ok(())
}
fn run() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() < 3 {
        return Err(usage("storetool DIR writer|reader|figures [options]"));
    }
    let dir = Path::new(&a[1]);
    if a[2] == "figures" {
        let (Some(entries), rest) = (a.get(3), a.get(4..).unwrap_or_default()) else {
            return Err(usage("figures ENTRIES [--set NAME=VALUE]..."));
        };
        let mut options = Options::default();
        let mut pairs = rest.iter();
        while let Some(flag) = pairs.next() {
            match (flag.as_str(), pairs.next()) {
                ("--set", Some(pair)) => set(&mut options, pair)?,
                _ => return Err(usage("figures ENTRIES [--set NAME=VALUE]...")),
            }
        }
        return figures(dir, number(entries)?, options);
    }
    if !matches!(a[2].as_str(), "writer" | "reader") {
        return Err(usage("expected writer, reader, or figures"));
    }
    let mut options = Options::default();
    let mut stop = None;
    let mut no_pin = false;
    let mut i = 3;
    while i < a.len() {
        match a[i].as_str() {
            "--small" => options = Options::small(),
            "--set" => {
                i += 1;
                set(
                    &mut options,
                    a.get(i).ok_or_else(|| usage("missing name=value"))?,
                )?;
            }
            "--no-pin" if a[2] == "reader" => no_pin = true,
            "--stop-after-disk-ops" if a[2] == "writer" => {
                i += 1;
                stop = Some(number(
                    a.get(i).ok_or_else(|| usage("missing stop count"))?,
                )?);
            }
            _ => return Err(usage("unknown option")),
        }
        i += 1;
    }
    let mut disk: Arc<dyn Disk> = Arc::new(RealDisk::stopping(dir, stop));
    if no_pin {
        disk = Arc::new(NoPin(disk));
    }
    let mut writer = if a[2] == "writer" {
        Some(Writer::open(disk.clone(), options.clone())?)
    } else {
        None
    };
    let reader = if writer.is_none() {
        Some(Reader::open(disk, options)?)
    } else {
        None
    };
    let number = if let Some(w) = &writer {
        w.commit_number()
    } else {
        reader
            .as_ref()
            .ok_or_else(|| usage("missing reader"))?
            .commit_number()
    };
    println!("open {number}");
    io::stdout().flush()?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let a: Vec<_> = line.split_whitespace().collect();
        let result = if let Some(w) = &mut writer {
            writer_command(w, &a)
        } else {
            read_command(reader.as_ref().ok_or_else(|| usage("missing reader"))?, &a)
        };
        if let Err(e) = result {
            error(&e);
        }
        io::stdout().flush()?;
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            error(&e);
            std::process::ExitCode::FAILURE
        }
    }
}
