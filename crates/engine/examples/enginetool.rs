//! Drive the real engine below its filesystem source and readers. Not product code.
use jsr_engine::{
    Bounds, Engine, Error, FolderSource, GeneratedSource, Index, Kind, Options, Result,
    helper::{Answer, HelperResult, Readers},
};
use jsr_meaning::DIMENSIONS;
use jsr_scans::{
    Drawer, Pages, Recognizer, Session,
    drawing::{Page, Pixels, Refused},
    runner::{Line, PageResult},
};
use jsr_store::disk::{Disk, RealDisk};
use std::{
    ffi::OsString,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
/// Counts the memory in use, for the figures' peak. It limits nothing.
#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);
fn usage(message: &str) -> Error {
    Error::new(Kind::Usage, message)
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => std::process::ExitCode::from(code),
        Err(e) => {
            eprintln!("enginetool: {e}");
            std::process::ExitCode::from(match e.kind {
                Kind::Damaged => 2,
                Kind::Locked => 3,
                _ => 1,
            })
        }
    }
}
fn run() -> Result<u8> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (cmd, args) = args
        .split_first()
        .ok_or_else(|| usage("expected command"))?;
    match cmd.to_str().ok_or_else(|| usage("expected text command"))? {
        "run" => {
            let (index, args) = args
                .split_first()
                .ok_or_else(|| usage("run <index-dir> <folder>... --helper-cmd <command>"))?;
            let (options, paths) = Options::parse(args)?;
            let index = Path::new(index);
            let folders = jsr_engine::canonical_folders(&paths, index)?;
            let mut engine = Engine::open(index, options)?;
            let report = engine.run(&folders, &FolderSource, &mut std::io::stdout().lock())?;
            println!("report {report}");
            Ok(0)
        }
        "forget" | "upkeep" => {
            let (options, paths) = Options::parse(args)?;
            let [index] = paths.as_slice() else {
                return Err(usage("expected index folder"));
            };
            let mut engine = Engine::open(index, options)?;
            if cmd == "forget" {
                let (r, b, h) = engine.forget()?;
                println!("forgot {{\"records\":{r},\"bytes\":{b},\"still_held_bytes\":{h}}}");
                Ok(if h > 0 { 4 } else { 0 })
            } else {
                while engine.upkeep()? {}
                println!("upkeep {}", engine.writer.commit_number());
                Ok(0)
            }
        }
        "figures" => {
            let [n] = args else {
                return Err(usage("figures <files>"));
            };
            figures(
                n.to_str()
                    .ok_or_else(|| usage("invalid size"))?
                    .parse()
                    .map_err(|_| usage("invalid size"))?,
            )?;
            Ok(0)
        }
        "code-search" | "exact-search" => {
            meaning_figures(cmd.to_str() == Some("exact-search"), args)?;
            Ok(0)
        }
        "queries" => {
            let [folder, questions] = args else {
                return Err(usage("queries <index-dir> <questions.txt>"));
            };
            let disk: Arc<dyn Disk> = Arc::new(RealDisk::new(Path::new(folder)));
            let index = Index::reader(jsr_store::Reader::open(
                disk.clone(),
                Options::default().store(),
            )?)?;
            let pieces = index.reader.pieces()?;
            println!(
                "word pieces: {} bytes={}",
                pieces.len(),
                pieces.iter().map(|(_, bytes)| bytes).sum::<u64>()
            );
            let questions = std::fs::read_to_string(questions)?;
            let mut times = Vec::new();
            let mut bytes = 0;
            for (i, question) in questions.lines().enumerate() {
                let before = disk.stats()?;
                let start = Instant::now();
                let hits = index.search(question, 10)?;
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                let read = (disk.stats()? - before).read_bytes;
                println!(
                    "query={} words={} ms={ms:.3} read-bytes={read} hits={}",
                    i + 1,
                    question.split_whitespace().count(),
                    hits.len()
                );
                times.push(ms);
                bytes += read;
            }
            times.sort_by(f64::total_cmp);
            println!(
                "questions={} total-ms={:.3} median-ms={:.3} max-ms={:.3} read-bytes={bytes} peak-memory={}",
                times.len(),
                times.iter().sum::<f64>(),
                times.get(times.len() / 2).copied().unwrap_or(0.0),
                times.last().copied().unwrap_or(0.0),
                ALLOCATOR.max_allocated()
            );
            Ok(0)
        }
        _ => Err(usage("unknown command")),
    }
}

fn meaning_figures(exact: bool, args: &[OsString]) -> Result<()> {
    let [folder, hex, rest @ ..] = args else {
        return Err(usage("expected <index-dir> <question-vector-hex> [<n>]"));
    };
    let limit = match rest {
        [] => 10,
        [n] => n
            .to_str()
            .ok_or_else(|| usage("expected text argument"))?
            .parse()
            .map_err(|_| usage("invalid limit"))?,
        _ => return Err(usage("expected <index-dir> <question-vector-hex> [<n>]")),
    };
    let hex = hex
        .to_str()
        .ok_or_else(|| usage("expected text argument"))?
        .as_bytes();
    if hex.len() != DIMENSIONS * 8 {
        return Err(usage("question must have 384 numbers"));
    }
    let mut question = [0.0; DIMENSIONS];
    for (value, digits) in question.iter_mut().zip(hex.as_chunks::<8>().0) {
        let mut bytes = [0; 4];
        for (byte, &[high, low]) in bytes.iter_mut().zip(digits.as_chunks::<2>().0) {
            let digit = |b: u8| {
                char::from(b)
                    .to_digit(16)
                    .ok_or_else(|| usage("invalid hex digit"))
            };
            *byte = (digit(high)? * 16 + digit(low)?) as u8;
        }
        *value = f32::from_le_bytes(bytes);
    }
    let disk = Arc::new(RealDisk::new(Path::new(folder)));
    let index = Index::reader(jsr_store::Reader::open(
        disk.clone(),
        Options::default().store(),
    )?)?;
    if !exact {
        disk.measure_pages()?;
    }
    let before = disk.stats()?;
    let (figures, counts) = index.measure_meaning(&question, limit, exact)?;
    let stats = disk.stats()? - before;
    if exact {
        println!(
            "exact-search pass-ns={} hits-ns={} places={} passages={} read-bytes={} read-calls={}",
            figures.pass.as_nanos(),
            figures.hits.as_nanos(),
            figures.places,
            figures.passages,
            stats.read_bytes,
            stats.read_calls,
        );
    } else {
        let (walk, score, (pages, reread)) = if let Some(walk) = figures.walk {
            (
                walk.as_nanos(),
                figures.score.as_nanos(),
                disk.page_counts()?,
            )
        } else {
            // Above the code limit, the exact pass takes the place of candidate scoring.
            (0, figures.pass.as_nanos(), (0, 0))
        };
        println!(
            "code-search walk-ns={walk} score-ns={score} hits-ns={} rows={} passages={} groups={} places={} read-bytes={} read-calls={} pages={pages} pages-reread={reread}",
            figures.hits.as_nanos(),
            counts.rows,
            counts.passages,
            counts.groups_scored,
            counts.places_scored,
            stats.read_bytes,
            stats.read_calls,
        );
    }
    Ok(())
}

fn step(engine: &Engine) -> (u64, u64, u64) {
    let l = engine.largest;
    (l.step_read, l.step_written, l.merge_bytes)
}
fn figures(files: u64) -> Result<()> {
    // Reserve a private directory atomically: process IDs can be reused after a crash,
    // and independent namespaces can report the same PID on this machine.
    let root = (0..128)
        .find_map(|attempt| {
            let path = std::env::temp_dir().join(format!(
                "jsr-engine-figures-{}-{files}-{attempt}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => Some(Ok(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        })
        .ok_or_else(|| usage("cannot reserve a private figures directory"))??;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let disk: Arc<dyn Disk> = Arc::new(RealDisk::new(&root));
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let folders = [PathBuf::from("generated")];
    let mut sink = std::io::sink();
    for (label, changed) in [
        ("first run", 0),
        ("nothing changed", 0),
        ("ten changed", 10.min(files)),
    ] {
        let before = disk.stats()?;
        let start = Instant::now();
        engine.fingerprinted = 0;
        engine.readers_run = 0;
        engine.run(&folders, &GeneratedSource { files, changed }, &mut sink)?;
        let stats = disk.stats()? - before;
        println!(
            "{label}: read-bytes={} written-bytes={} seconds={:.6} fingerprinted={}",
            stats.read_bytes,
            stats.written_bytes,
            start.elapsed().as_secs_f64(),
            engine.fingerprinted
        );
    }
    let largest = step(&engine);
    drop(engine);
    let fresh: Arc<dyn Disk> = Arc::new(RealDisk::new(&root));
    let before = fresh.stats()?;
    let start = Instant::now();
    let index = Index::reader(jsr_store::Reader::open(fresh.clone(), options.store())?)?;
    let hits = index.search("00000000", 10)?;
    let stats = fresh.stats()? - before;
    println!(
        "opening and one search: read-bytes={} written-bytes={} seconds={:.6} hits={}",
        stats.read_bytes,
        stats.written_bytes,
        start.elapsed().as_secs_f64(),
        hits.len()
    );
    let before = fresh.stats()?;
    let start = Instant::now();
    let hits = index.search("generated alpha", 10)?;
    let stats = fresh.stats()? - before;
    println!(
        "one common-word search: read-bytes={} written-bytes={} seconds={:.6} hits={}",
        stats.read_bytes,
        stats.written_bytes,
        start.elapsed().as_secs_f64(),
        hits.len()
    );
    drop(index);
    let mut engine = Engine::on_disk(disk.clone(), options)?;
    let before = disk.stats()?;
    let start = Instant::now();
    while engine.upkeep()? {}
    let stats = disk.stats()? - before;
    println!(
        "upkeep: read-bytes={} written-bytes={} seconds={:.6}",
        stats.read_bytes,
        stats.written_bytes,
        start.elapsed().as_secs_f64()
    );
    let later = step(&engine);
    let largest = (
        largest.0.max(later.0),
        largest.1.max(later.1),
        largest.2.max(later.2),
    );
    println!(
        "largest upkeep step: table read-bytes={} written-bytes={} word-pieces input-bytes={}",
        largest.0, largest.1, largest.2
    );
    let mut levels: std::collections::BTreeMap<u32, (u64, u64)> = Default::default();
    for (level, _, length, ..) in engine.writer.reader().levels()? {
        let entry = levels.entry(level).or_default();
        entry.0 += 1;
        entry.1 += length;
    }
    for (level, (files, bytes)) in levels {
        println!("table level {level}: files={files} bytes={bytes}");
    }
    let pieces = engine.writer.reader().pieces()?;
    println!(
        "word pieces: {} bytes={}",
        pieces.len(),
        pieces.iter().map(|(_, length)| length).sum::<u64>()
    );
    println!("peak memory in use: {} bytes", ALLOCATOR.max_allocated());
    drop(engine);
    pages_figures(&root, (files / 100).max(10))?;
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// Every file of the pages folder read as one scanned page left for recognition.
struct Scanned;
impl Readers for Scanned {
    fn read(&self, _: &[u8], _: &mut File, _: &str, _: &Bounds) -> Result<HelperResult> {
        Ok(HelperResult::Answer(Answer {
            parts: vec![
                ("outcome".into(), b"no-text".to_vec()),
                ("to-recognize".into(), b"1\n".to_vec()),
            ],
        }))
    }
}
/// A page drawn as 8 by 8 pixels of the file's first bytes.
struct Drawn(Vec<u8>);
struct ScriptedDrawer;
impl Drawer<File> for ScriptedDrawer {
    type Pages = Drawn;
    fn open(&self, mut file: File, _: [u8; 32], _: &str) -> jsr_scans::Result<Option<Drawn>> {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(Some(Drawn(bytes)))
    }
}
impl Pages for Drawn {
    fn start(&mut self) -> jsr_scans::Result<std::result::Result<(), Refused>> {
        Ok(Ok(()))
    }
    fn page(&mut self, _: u64) -> jsr_scans::Result<Page> {
        let mut gray = vec![0; 64];
        for (g, b) in gray.iter_mut().zip(&self.0) {
            *g = *b;
        }
        Ok(Page::Pixels(Pixels {
            width: 8,
            height: 8,
            gray,
            notes: String::new(),
        }))
    }
}
/// A runner that answers one line for every page.
struct ScriptedRunner;
impl Recognizer for ScriptedRunner {
    fn prepare(&mut self) -> std::result::Result<Option<PageResult>, String> {
        Ok(None)
    }
    fn recognize(&mut self, _: u32, _: u32, _: &[u8]) -> std::result::Result<PageResult, String> {
        Ok(PageResult::Lines(vec![Line {
            text: "scanned page words".into(),
            corners: [[0.0, 0.0]; 4],
            confidence: 1.0,
        }]))
    }
    fn previous_answer_failed(&self) -> bool {
        false
    }
    fn finish(&mut self) -> std::result::Result<bool, String> {
        Ok(true)
    }
    fn close(&mut self) -> std::result::Result<(), String> {
        Ok(())
    }
}
/// A folder of files with one scanned page each, through a scripted reader, drawer and
/// runner: first run, nothing changed, ten changed.
fn pages_figures(root: &Path, files: u64) -> Result<()> {
    let folder = root.join("pages");
    std::fs::create_dir(&folder)?;
    let name = |i: u64| folder.join(format!("{:02}/{i:08}.png", i % 100));
    for i in 0..files {
        let path = name(i);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, format!("scanned page {i:08}"))?;
    }
    let index = root.join("pages-index");
    let options = Options {
        now: Some(10_000_000_000),
        models: Some(root.join("models")),
        runtime: Some(root.join("runtime")),
        ..Options::default()
    };
    let disk: Arc<dyn Disk> = Arc::new(RealDisk::new(&index));
    let mut engine = Engine::on_disk(disk.clone(), options)?;
    engine.readers = Arc::new(Scanned);
    let folders = jsr_engine::canonical_folders(std::slice::from_ref(&folder), &index)?;
    let mut sink = std::io::sink();
    for (label, changed) in [
        ("first run", 0),
        ("nothing changed", 0),
        ("ten changed", 10.min(files)),
    ] {
        for i in 0..changed {
            std::fs::write(name(i), format!("changed scanned page {i:08}"))?;
        }
        let mut session = Session::new(Box::new(|| Ok(Ok(ScriptedRunner))));
        let before = disk.stats()?;
        let start = Instant::now();
        engine.run_with(
            &folders,
            &FolderSource,
            &ScriptedDrawer,
            &mut session,
            &mut sink,
        )?;
        let stats = disk.stats()? - before;
        println!(
            "pages {label} ({files} files of one scanned page): read-bytes={} written-bytes={} seconds={:.6} fingerprinted={} visited={} recognized={}",
            stats.read_bytes,
            stats.written_bytes,
            start.elapsed().as_secs_f64(),
            engine.fingerprinted,
            engine.scan_visits,
            engine.summary.recognition.recognized
        );
    }
    Ok(())
}
