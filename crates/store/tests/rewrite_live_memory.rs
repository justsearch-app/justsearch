#![allow(clippy::unwrap_used)]
use jsr_store::{Options, Writer, disk::RealDisk};
use std::{env, fs, path::PathBuf, process::Command, sync::Arc, time::Instant};

#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);

const CHILD: &str = "JSR_REWRITE_CAP_CHILD";
const SMALL: usize = 256;
const VALUE: usize = 8192;

fn options() -> Options {
    Options {
        block_bytes: 64 * 1024,
        table_file_bytes: 512 * 1024,
        upkeep_bytes: 32 * 1024,
        cache_bytes: 1024 * 1024,
        ..Options::small()
    }
}

struct Work(PathBuf);
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn rewrite_live_memory() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = env::var_os(CHILD) {
        let mut w = Writer::open(Arc::new(RealDisk::new(PathBuf::from(path))), options())?;
        let old = w.commit_number();
        let live_at_start = ALLOCATOR.allocated();
        let startup_peak = ALLOCATOR.max_allocated();
        let load = fs::read_to_string("/proc/loadavg").unwrap_or_else(|_| "unavailable".into());
        let started = Instant::now();
        let work = w.rewrite_table()?;
        let elapsed = started.elapsed().as_secs_f64();
        let peak = ALLOCATOR.max_allocated();
        assert_eq!(
            (work.commit, work.step, work.more),
            (old + 1, "rewrite", false)
        );
        assert!(work.input_bytes > options().upkeep_bytes);
        assert!(work.written_bytes >= work.input_bytes / 2);
        println!(
            "rewrite-cap {} input={} read={} written={} startup-peak={startup_peak} seconds={elapsed:.6} load={}",
            peak.saturating_sub(live_at_start),
            work.input_bytes,
            work.read_bytes,
            work.written_bytes,
            load.trim()
        );
        w.reader().check()?;
        return Ok(());
    }

    let parent = env::temp_dir().join(format!("jsr-rewrite-cap-{}", std::process::id()));
    fs::create_dir(&parent)?;
    let work = Work(parent);
    let mut peaks = Vec::new();
    let mut input_sizes = Vec::new();
    for rows in [SMALL, SMALL * 8] {
        let dir = work.0.join(rows.to_string());
        fs::create_dir(&dir)?;
        // Build each input in two commits with one large input each. Running the rewrite
        // in a fresh process excludes both commit construction and old cache state.
        let mut w = Writer::open(
            Arc::new(RealDisk::new(&dir)),
            Options {
                table_file_bytes: 32 * 1024 * 1024,
                max_file_bytes: 64 * 1024 * 1024,
                ..options()
            },
        )?;
        for i in 0..rows {
            w.put(&(i as u32).to_be_bytes(), &[213; VALUE])?;
            if i + 1 == rows / 2 || i + 1 == rows {
                w.commit()?;
            }
        }
        let runs = w.reader().levels()?;
        assert_eq!(runs.len(), 2);
        input_sizes.push(runs.iter().map(|run| run.2).sum::<u64>());
        drop(w);
        let output = Command::new(env::current_exe()?)
            .args(["--exact", "rewrite_live_memory", "--nocapture"])
            .env(CHILD, dir)
            .output()?;
        let stdout = String::from_utf8(output.stdout)?;
        println!("rows={rows}\n{stdout}");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let line = stdout
            .lines()
            .find(|line| line.starts_with("rewrite-cap "))
            .unwrap();
        peaks.push(
            line.split_ascii_whitespace()
                .nth(1)
                .unwrap()
                .parse::<usize>()?,
        );
    }
    assert!(
        input_sizes[1] >= 7 * input_sizes[0],
        "inputs did not grow about eightfold"
    );
    assert!(
        peaks[1] < 6 * peaks[0],
        "live heap grew approximately with table size: input={input_sizes:?}, heap={peaks:?}"
    );
    Ok(())
}
