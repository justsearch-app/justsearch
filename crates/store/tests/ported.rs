//! Small real-disk cases migrated from A8-A10, OWN1/2, G1/G3, C4/C7/C12/C13.
#![allow(clippy::unwrap_used)]
use jsr_store::{
    Kind, Options, Reader, Writer,
    disk::{Disk, RealDisk},
};
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
/// Windows: the ordinary user cannot make a symbolic link without Developer Mode; the tests
/// that need one are left out of the Windows run (tools/windows/left-out.tsv).
#[cfg(windows)]
use std::os::windows::fs::symlink_file as symlink;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
static SERIAL: AtomicUsize = AtomicUsize::new(0);
// Keep process spawning separate from the other scenarios' real disk locks.
static SCENARIOS: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct Scratch(PathBuf);
impl Scratch {
    fn new(tag: &str) -> Result<Self> {
        let p = std::env::temp_dir().join(format!(
            "jsr-ported-{tag}-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p)?;
        Ok(Self(p))
    }
    fn disk(&self) -> Arc<RealDisk> {
        Arc::new(RealDisk::new(&self.0))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    File(u32, Vec<u8>),
    Link(PathBuf),
    Directory,
}
fn image(folder: &Path) -> Result<BTreeMap<String, Entry>> {
    fs::read_dir(folder)?
        .map(|e| {
            let p = e?.path();
            let m = fs::symlink_metadata(&p)?;
            let entry = if m.is_symlink() {
                Entry::Link(fs::read_link(&p)?)
            } else if m.is_dir() {
                Entry::Directory
            } else {
                Entry::File(mode(&m), read_unless_locked(&p)?)
            };
            Ok((p.file_name().unwrap().to_str().unwrap().to_owned(), entry))
        })
        .collect()
}
/// The permission bits on Unix; on Windows, which has no such bits, the read-only flag.
fn mode(m: &fs::Metadata) -> u32 {
    #[cfg(unix)]
    return m.permissions().mode() & 0o777;
    #[cfg(windows)]
    return u32::from(m.permissions().readonly());
}
/// On Windows a file another process has locked cannot be read (error 33); the store never
/// reads its lock files, so such a file is compared by its length only.
fn read_unless_locked(p: &Path) -> std::io::Result<Vec<u8>> {
    match fs::read(p) {
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(33) => {
            Ok(format!("locked, {} bytes", fs::metadata(p)?.len()).into_bytes())
        }
        r => r,
    }
}
fn record(id: u8) -> Vec<u8> {
    jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [id; 32],
            kind: "unknown",
            form: 1,
            given: b"",
            maker: b"test",
            bounds: b"",
        },
        &[jsr_record::Part {
            name: "opaque",
            bytes: b"record",
        }],
    )
    .unwrap()
}
fn populate(d: Arc<RealDisk>) -> Result<Writer> {
    let mut w = Writer::open(d, Options::small())?;
    for i in 0u32..40 {
        w.put(&i.to_be_bytes(), &[b'v'; 40])?;
    }
    w.add_record(&record(1))?;
    w.add_piece("piece", &[42; 600])?;
    w.commit()?;
    Ok(w)
}
fn drain(w: &mut Writer) -> Result {
    for _ in 0..3000 {
        if !w.upkeep()?.more {
            return Ok(());
        }
    }
    Err("upkeep did not settle".into())
}
fn all(r: &Reader) -> Result {
    assert_eq!(r.range(None, None, usize::MAX)?.len(), 40);
    assert_eq!(r.get(&0u32.to_be_bytes())?, Some(vec![b'v'; 40]));
    let rec = record(1);
    let key = jsr_record::Record::read(&rec, 4096, None)?.key;
    assert_eq!(r.record_keys(b"")?, vec![key.to_vec()]);
    assert_eq!(r.record(key)?, Some(rec.clone()));
    assert_eq!(r.pieces()?, vec![("piece".to_owned(), 600)]);
    assert_eq!(r.piece("piece", 0, 600)?, Some(vec![42; 600]));
    r.check()?;
    Ok(())
}
#[test]
fn a8_real_readers_change_no_names_sizes_or_bytes() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("read-only")?;
    drop(populate(s.disk())?);
    let before = image(&s.0)?;
    {
        let r = Reader::open(s.disk(), Options::small())?;
        all(&r)?;
    }
    assert_eq!(image(&s.0)?, before);
    let w = Writer::open(s.disk(), Options::small())?;
    let before = image(&s.0)?;
    {
        let r = Reader::open(s.disk(), Options::small())?;
        all(&r)?;
    }
    assert_eq!(image(&s.0)?, before);
    drop(w);
    Ok(())
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn child(folder: &Path, action: &str, mask: &str) -> Result<Process> {
    // Unix: the child runs under the given file creation mask. Windows has no such mask.
    #[cfg(unix)]
    let mut command = Command::new("sh");
    #[cfg(unix)]
    command
        .args([
            "-c",
            "umask \"$1\"; shift; exec \"$@\"",
            "store-check",
            mask,
        ])
        .arg(std::env::current_exe()?);
    #[cfg(windows)]
    let mut command = {
        let _ = mask;
        Command::new(std::env::current_exe()?)
    };
    let mut p = command
        .args(["--exact", "process_helper", "--nocapture"])
        .env("JSR_PORT_FOLDER", folder)
        .env("JSR_PORT_ACTION", action)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut lines = BufReader::new(p.stdout.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        if lines.read_line(&mut line)? == 0 {
            let mut err = String::new();
            p.stderr.take().unwrap().read_to_string(&mut err)?;
            return Err(format!("child ended before ready: {err}").into());
        }
        // Windows: the test harness may put its own text before the line.
        if line.trim().ends_with("READY") {
            break;
        }
    }
    p.stdout = Some(lines.into_inner());
    Ok(Process(p))
}
fn finish(p: &mut Process) -> Result {
    p.0.stdin.take().unwrap().write_all(b"x")?;
    let status = p.0.wait()?;
    let mut err = String::new();
    p.0.stderr.take().unwrap().read_to_string(&mut err)?;
    assert!(status.success(), "child failed: {status}: {err}");
    Ok(())
}
#[test]
fn process_helper() -> Result {
    let Some(folder) = std::env::var_os("JSR_PORT_FOLDER") else {
        return Ok(());
    };
    let disk = Arc::new(RealDisk::new(PathBuf::from(folder)));
    let action = std::env::var("JSR_PORT_ACTION")?;
    let held = if action == "hold" {
        Some(Writer::open(disk.clone(), Options::small())?)
    } else {
        None
    };
    if action == "refused" {
        assert_eq!(
            Writer::open(disk.clone(), Options::small())
                .err()
                .map(|e| e.kind),
            Some(Kind::Locked)
        );
    }
    #[cfg(unix)]
    if action == "permissions" {
        let mut w = populate(disk.clone())?;
        for i in 0..8 {
            w.put(&[i], b"new")?;
            w.commit()?;
            drain(&mut w)?;
        }
        all_permissions(disk.as_ref())?;
        let r = Reader::open(disk.clone(), Options::small())?;
        r.check()?;
        all_permissions(disk.as_ref())?;
    }
    println!("READY");
    std::io::stdout().flush()?;
    std::io::stdin().read_exact(&mut [0])?;
    drop(held);
    Ok(())
}
#[cfg(unix)]
fn all_permissions(d: &RealDisk) -> Result {
    let names = d.list()?;
    assert!(names.len() >= 5);
    // RealDisk doesn't expose a path. The child is given its own directory explicitly.
    let folder = PathBuf::from(std::env::var_os("JSR_PORT_FOLDER").unwrap());
    for e in names {
        assert_eq!(
            fs::metadata(folder.join(&e.name))?.permissions().mode() & 0o077,
            0,
            "{}",
            e.name
        );
    }
    Ok(())
}
#[test]
fn a9_another_process_writer_is_refused_until_close_or_death() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("writer-lock")?;
    for dies in [false, true] {
        let mut first = child(&s.0, "hold", "022")?;
        let before = image(&s.0)?;
        let mut second = child(&s.0, "refused", "022")?;
        finish(&mut second)?;
        assert_eq!(image(&s.0)?, before);
        if dies {
            first.0.kill()?;
            first.0.wait()?;
        } else {
            finish(&mut first)?;
        }
        drop(Writer::open(s.disk(), Options::small())?);
    }
    Ok(())
}
/// Unix only: Windows has no file creation mask or owner mode bits; there a file takes its
/// folder's access list.
#[cfg(unix)]
#[test]
fn c13_masks_000_and_022_keep_every_file_private() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for mask in ["000", "022"] {
        let s = Scratch::new("mask")?;
        fs::set_permissions(&s.0, fs::Permissions::from_mode(0o755))?;
        let mut p = child(&s.0, "permissions", mask)?;
        finish(&mut p)?;
        assert_eq!(fs::metadata(&s.0)?.permissions().mode() & 0o777, 0o755);
    }
    Ok(())
}
#[test]
fn c13_an_absent_index_folder_is_refused_without_creation() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("absent")?;
    let p = s.0.join("absent");
    for writer in [false, true] {
        let d = Arc::new(RealDisk::new(&p));
        let kind = if writer {
            Writer::open(d, Options::small()).err().map(|e| e.kind)
        } else {
            Reader::open(d, Options::small()).err().map(|e| e.kind)
        };
        assert_eq!(kind, Some(Kind::Refused));
        assert!(!p.exists());
    }
    Ok(())
}
#[test]
fn a10_marker_variants_are_refused_unchanged_or_keep_the_suffix() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for bytes in [
        b"".as_slice(),
        b"Justsearch index folder\n",
        b"justsearch index folder",
        b"not a marker",
    ] {
        let s = Scratch::new("marker-bad")?;
        fs::write(s.0.join("justsearch-index"), bytes)?;
        let before = image(&s.0)?;
        assert_eq!(
            Reader::open(s.disk(), Options::small())
                .err()
                .map(|e| e.kind),
            Some(Kind::Refused)
        );
        assert_eq!(
            Writer::open(s.disk(), Options::small())
                .err()
                .map(|e| e.kind),
            Some(Kind::Refused)
        );
        assert_eq!(image(&s.0)?, before);
    }
    let s = Scratch::new("marker-dir")?;
    fs::create_dir(s.0.join("justsearch-index"))?;
    let before = image(&s.0)?;
    assert_eq!(
        Writer::open(s.disk(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::Refused)
    );
    assert_eq!(image(&s.0)?, before);
    let s = Scratch::new("marker-suffix")?;
    let bytes = [jsr_record::MARKER, b"ignored suffix"].concat();
    fs::write(s.0.join("justsearch-index"), &bytes)?;
    drop(Writer::open(s.disk(), Options::small())?);
    assert_eq!(fs::read(s.0.join("justsearch-index"))?, bytes);
    Ok(())
}
#[test]
fn a10_create_name_links_never_touch_existing_or_missing_targets() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for name in [
        "justsearch-index",
        "justsearch-index.new",
        "writer-lock",
        "commit-00000000000000000001",
        "commit-00000000000000000001.new",
        "pin-00000000000000000001",
        "run-00000000000000000001-00000000000000000001",
        "rec-00000000000000000001-00000000000000000000",
        "piece-00000000000000000001-stage00000000000000000000",
    ] {
        for exists in [false, true] {
            let s = Scratch::new("create-link")?;
            let outside = Scratch::new("sentinel")?;
            let target = outside.0.join("target");
            if exists {
                fs::write(&target, b"outside sentinel")?;
            }
            let before = image(&outside.0)?;
            let mut observed = real_disk::Observed::new(s.0.clone());
            observed.collision = Some((name.to_owned(), target));
            let disk = Arc::new(observed);
            if let Ok(mut w) = Writer::open(disk.clone(), Options::small()) {
                w.put(b"k", b"v")?;
                w.add_record(&record(1))?;
                if w.add_piece("part", b"piece").is_ok() {
                    let _ = w.commit();
                }
            }
            assert!(
                disk.planted.load(Ordering::Relaxed),
                "create name was not exercised: {name}"
            );
            assert_eq!(image(&outside.0)?, before, "{name} exists={exists}");
        }
    }
    let s = Scratch::new("dangling-lock")?;
    fs::write(s.0.join("justsearch-index"), jsr_record::MARKER)?;
    let outside = Scratch::new("dangling-lock-target")?;
    symlink(outside.0.join("missing"), s.0.join("writer-lock"))?;
    let before = image(&outside.0)?;
    assert_eq!(
        Writer::open(s.disk(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::Refused)
    );
    assert_eq!(image(&outside.0)?, before);
    Ok(())
}
#[test]
fn c12_every_opened_file_kind_refuses_links_for_reads_and_locks() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("link-kinds")?;
    drop(populate(s.disk())?);
    let original = image(&s.0)?;
    assert!(original.keys().any(|n| n.starts_with("rec-")));
    let outside = Scratch::new("links-outside")?;
    for (name, entry) in original {
        let Entry::File(_, bytes) = entry else {
            return Err("fixture not regular".into());
        };
        let target = outside.0.join("target");
        fs::write(&target, &bytes)?;
        fs::remove_file(s.0.join(&name))?;
        symlink(&target, s.0.join(&name))?;
        let before = image(&outside.0)?;
        let d = s.disk();
        assert_eq!(
            d.read(&name, 0, bytes.len()).err().map(|e| e.kind),
            Some(Kind::Refused),
            "read {name}"
        );
        for shared in [false, true] {
            assert_eq!(
                d.lock(&name, shared).err().map(|e| e.kind),
                Some(Kind::Refused),
                "lock {name}"
            );
        }
        assert!(d.create(&name, b"written through").is_err());
        assert_eq!(image(&outside.0)?, before);
        fs::remove_file(s.0.join(&name))?;
        fs::write(s.0.join(&name), bytes)?;
    }
    Ok(())
}
#[test]
fn c12_a_late_link_collision_cannot_write_outside() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for name in [
        "commit-00000000000000000002.new",
        "run-00000000000000000002-00000000000000000000",
    ] {
        for exists in [false, true] {
            let s = Scratch::new("late-link")?;
            let outside = Scratch::new("late-outside")?;
            let target = outside.0.join("target");
            if exists {
                fs::write(&target, b"outside sentinel")?;
            }
            let mut w = populate(s.disk())?;
            let before = image(&outside.0)?;
            symlink(&target, s.0.join(name))?;
            w.put(b"late", b"value")?;
            let _ = w.commit();
            drop(w);
            assert_eq!(image(&outside.0)?, before, "{name}");
            Writer::open(s.disk(), Options::small())?.reader().check()?;
        }
    }
    Ok(())
}
#[test]
fn own1_rejected_admission_and_abandoned_staging_leave_the_commit_intact() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("rejection")?;
    let mut w = populate(s.disk())?;
    let raw = record(2);
    // Seven malformed classes, including checksum-correct framing faults.
    let mut bad = Vec::new();
    let mut changed = raw.clone();
    changed[raw.len() - 34] ^= 1;
    bad.push(changed);
    bad.push(raw[..raw.len() - 9].to_vec());
    let mut changed = raw.clone();
    changed[..8].fill(255);
    bad.push(changed);
    let mut changed = raw.clone();
    changed[raw.len() - 1] ^= 1;
    bad.push(changed);
    let two_parts = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: [2; 32],
            kind: "unknown",
            form: 1,
            given: b"",
            maker: b"test",
            bounds: b"",
        },
        &[
            jsr_record::Part {
                name: "alpha",
                bytes: b"x",
            },
            jsr_record::Part {
                name: "omega",
                bytes: b"y",
            },
        ],
    )?;
    let at = two_parts.windows(5).position(|b| b == b"omega").unwrap();
    for name in [b"aaaaa", b"alpha"] {
        let mut changed = two_parts.clone();
        changed[at..at + 5].copy_from_slice(name);
        let end = changed.len() - 32;
        let sum = jsr_record::checksum(&changed[..end]);
        changed[end..].copy_from_slice(&sum);
        bad.push(changed);
    }
    let mut changed = raw.clone();
    changed[41] = b'!';
    let end = changed.len() - 32;
    let sum = jsr_record::checksum(&changed[..end]);
    changed[end..].copy_from_slice(&sum);
    bad.push(changed);
    for raw in bad {
        assert_eq!(
            w.add_record(&raw).err().map(|e| e.kind),
            Some(Kind::Damaged)
        );
        all(w.reader())?;
    }
    let committed_names = image(&s.0)?;
    w.put(b"uncommitted", b"discard")?;
    w.add_record(&record(3))?;
    w.add_piece("staged", b"discard")?;
    let abandoned: Vec<_> = s
        .disk()
        .list()?
        .into_iter()
        .filter(|e| !committed_names.contains_key(&e.name))
        .map(|e| e.name)
        .collect();
    assert!(!abandoned.is_empty(), "no physical staging was exercised");
    all(w.reader())?;
    drop(w);
    let mut w = Writer::open(s.disk(), Options::small())?;
    all(w.reader())?;
    for name in abandoned {
        assert!(
            !s.0.join(&name).exists(),
            "abandoned staging remains: {name}"
        );
    }
    w.put(b"valid", b"after-rejection")?;
    w.commit()?;
    assert_eq!(w.reader().get(b"valid")?, Some(b"after-rejection".to_vec()));
    w.reader().check()?;
    Ok(())
}
#[test]
fn own1_binary_keys_cycle_and_idle_upkeep_changes_nothing() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("cycle")?;
    let mut w = Writer::open(s.disk(), Options::small())?;
    for (k, v) in [
        (b"".as_slice(), b"".as_slice()),
        (b"\0", b"\xff"),
        (b"\xff", b"\0"),
    ] {
        w.put(k, v)?;
    }
    w.delete(b"absent")?;
    w.put(b"cycle", b"one")?;
    w.delete(b"cycle")?;
    w.put(b"cycle", b"two")?;
    let a = record(1);
    let mut b = a.clone();
    b[41] = b'x';
    let end = b.len() - 32;
    let sum = jsr_record::checksum(&b[..end]);
    b[end..].copy_from_slice(&sum);
    w.add_record(&a)?;
    w.add_record(&b)?;
    w.commit()?;
    drain(&mut w)?;
    assert_eq!(w.reader().record_keys(&[1; 32])?.len(), 2);
    assert_eq!(w.reader().get(b"cycle")?, Some(b"two".to_vec()));
    assert_eq!(w.reader().get(b"")?, Some(vec![]));
    assert_eq!(w.reader().get(b"\0")?, Some(vec![255]));
    assert_eq!(w.reader().get(b"\xff")?, Some(vec![0]));
    for (k, _) in w.reader().range(None, None, usize::MAX)? {
        w.delete(&k)?;
    }
    for k in w.reader().record_keys(b"")? {
        w.remove_record(&k)?;
    }
    w.commit()?;
    drain(&mut w)?;
    assert!(w.reader().range(None, None, usize::MAX)?.is_empty());
    assert!(w.reader().record_keys(b"")?.is_empty());
    let before = image(&s.0)?;
    let number = w.commit_number();
    let u = w.upkeep()?;
    assert_eq!(u.step, "none");
    assert_eq!(u.commit, number);
    assert!(!u.more);
    assert_eq!(image(&s.0)?, before);
    Ok(())
}
#[test]
fn g3_real_committed_trailers_and_short_record_files_are_damage() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for prefix in ["commit-", "run-", "piece-", "rec-"] {
        for short in [false, true] {
            if short && prefix != "rec-" {
                continue;
            }
            let s = Scratch::new("extent")?;
            drop(populate(s.disk())?);
            let name = s
                .disk()
                .list()?
                .into_iter()
                .find(|e| e.name.starts_with(prefix))
                .unwrap()
                .name;
            let mut b = fs::read(s.0.join(&name))?;
            if short {
                b.pop();
            } else {
                b.extend_from_slice(b"UNCOMMITTED-TRAILER");
            }
            fs::write(s.0.join(name), b)?;
            let before = image(&s.0)?;
            assert_eq!(
                Reader::open(s.disk(), Options::small())
                    .and_then(|r| r.check())
                    .err()
                    .map(|e| e.kind),
                Some(Kind::Damaged),
                "{prefix} short={short}"
            );
            assert_eq!(image(&s.0)?, before);
        }
    }
    Ok(())
}
#[test]
fn c7_real_earlier_form_is_distinct_and_unchanged() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("form1")?;
    for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/form1"))? {
        let p = entry?.path();
        fs::copy(&p, s.0.join(p.file_name().unwrap()))?;
    }
    let before = image(&s.0)?;
    assert_eq!(
        Reader::open(s.disk(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::AnotherForm)
    );
    assert_eq!(
        Writer::open(s.disk(), Options::small())
            .err()
            .map(|e| e.kind),
        Some(Kind::AnotherForm)
    );
    assert_eq!(image(&s.0)?, before);
    Ok(())
}
#[test]
fn c4_real_deletion_drain_halves_table_and_clears_deepest_deletions() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("shrink")?;
    let o = Options {
        block_bytes: 128,
        table_file_bytes: 512,
        upkeep_bytes: 1800,
        ..Options::small()
    };
    let mut w = Writer::open(s.disk(), o.clone())?;
    for turn in 0u32..10 {
        for i in turn * 16..(turn + 1) * 16 {
            w.put(
                &i.to_be_bytes(),
                &jsr_record::checksum(&i.to_be_bytes()).repeat(4),
            )?;
        }
        w.commit()?;
        drain(&mut w)?;
    }
    let levels = w.reader().levels()?;
    assert!(
        levels
            .iter()
            .map(|r| r.0)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            >= 3
    );
    let before: u64 = levels.iter().map(|r| r.2).sum();
    for i in 0u32..144 {
        w.delete(&i.to_be_bytes())?;
    }
    w.commit()?;
    drain(&mut w)?;
    let levels = w.reader().levels()?;
    assert!(2 * levels.iter().map(|r| r.2).sum::<u64>() < before);
    let deepest = levels.iter().map(|r| r.0).max().unwrap();
    assert!(levels.iter().filter(|r| r.0 == deepest).all(|r| r.4 == 0));
    assert_eq!(w.reader().range(None, None, usize::MAX)?.len(), 16);
    w.reader().check()?;
    drop(w);
    Reader::open(s.disk(), o)?.check()?;
    Ok(())
}
#[path = "support/real_disk.rs"]
mod real_disk;
type Limit = (&'static str, u64, fn(&mut Options, u64));
fn limits() -> Vec<Limit> {
    vec![
        ("block", (1 << 32) - 2, |o, n| o.block_bytes = n as usize),
        ("record-file", 1 << 48, |o, n| {
            o.record_file_bytes = n as usize
        }),
        ("rewrite", 1 << 48, |o, n| o.rewrite_dead_bytes = n),
        ("upkeep", 1 << 48, |o, n| o.upkeep_bytes = n),
        ("item", (1 << 32) - 2, |o, n| o.max_item_bytes = n as usize),
        ("file", 1 << 48, |o, n| o.max_file_bytes = n),
        ("manifest", 1 << 48, |o, n| {
            o.max_manifest_bytes = n as usize
        }),
        ("index", 1 << 48, |o, n| o.max_index_bytes = n as usize),
        ("fanout", 1 << 32, |o, n| o.run_fanout = n as usize),
        ("level0", 1 << 32, |o, n| o.level0_files = n as usize),
        ("files", (1 << 32) - 1, |o, n| o.max_files = n as usize),
        ("attempts", 1 << 32, |o, n| o.open_attempts = n as usize),
        ("table", 1 << 48, |o, n| o.table_file_bytes = n),
        ("cache", 1 << 48, |o, n| o.cache_bytes = n),
    ]
}
#[test]
fn g1_own2_real_invalid_options_make_no_disk_call_and_ceilings_work() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for committed in [false, true] {
        let s = Scratch::new("options")?;
        if committed {
            drop(populate(s.disk())?);
        }
        let mut valid = vec![
            Options::small(),
            Options {
                rewrite_dead_bytes: 0,
                ..Options::small()
            },
            Options {
                cache_bytes: 0,
                ..Options::small()
            },
        ];
        let mut invalid = Vec::new();
        for (name, ceiling, set) in limits() {
            for value in [ceiling + 1, u64::MAX, 0] {
                if value == 0 && matches!(name, "rewrite" | "cache") {
                    continue;
                }
                let mut o = Options::small();
                set(&mut o, value);
                invalid.push(o);
            }
            let mut o = Options::small();
            set(&mut o, ceiling);
            if name == "block" {
                o.max_item_bytes = ceiling as usize;
            }
            if name == "record-file" {
                o.max_file_bytes = ceiling;
                o.upkeep_bytes = ceiling;
            }
            if name == "table" {
                o.max_file_bytes = ceiling;
            }
            valid.push(o);
        }
        for value in [63, (1 << 48) + 1] {
            let mut o = Options::small();
            o.table_file_bytes = value;
            invalid.push(o);
        }
        let o = Options {
            run_fanout: 1,
            ..Options::small()
        };
        invalid.push(o);
        for o in invalid {
            let d = Arc::new(real_disk::Observed::new(s.0.clone()));
            let before = image(&s.0)?;
            assert_eq!(
                Reader::open(d.clone(), o.clone()).err().map(|e| e.kind),
                Some(Kind::Usage),
                "{o:?}"
            );
            assert_eq!(
                Writer::open(d.clone(), o.clone()).err().map(|e| e.kind),
                Some(Kind::Usage),
                "{o:?}"
            );
            assert_eq!(d.calls.load(Ordering::Relaxed), 0, "{o:?}");
            assert_eq!(image(&s.0)?, before);
        }
        for o in valid {
            let before = image(&s.0)?;
            Reader::open(s.disk(), o.clone())?.check()?;
            assert_eq!(image(&s.0)?, before);
            Writer::open(s.disk(), o)?.reader().check()?;
        }
    }
    Ok(())
}
/// The commit list's checksum alone cannot authorize an out-of-order level list.
#[test]
fn lying_order_checksum_correct_false_level_order_is_damage() -> Result {
    let _scenario = SCENARIOS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = Scratch::new("lying-order")?;
    let mut w = Writer::open(s.disk(), Options::small())?;
    w.put(b"key", b"old")?;
    w.commit()?;
    w.put(b"key", b"new")?;
    w.commit()?;
    drop(w);
    let path = s.0.join("commit-00000000000000000002");
    let mut b = fs::read(&path)?;
    // Set the first of two level-0 descriptors to level 1: a descending level list.
    let len = u32::from_le_bytes(b[24..28].try_into()?) as usize;
    let at = 28 + len + 8;
    b[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
    let end = b.len() - 32;
    let sum = jsr_record::checksum(&b[..end]);
    b[end..].copy_from_slice(&sum);
    fs::write(path, b)?;
    let before = image(&s.0)?;
    assert_eq!(
        Reader::open(s.disk(), Options::small())
            .and_then(|r| r.check())
            .err()
            .map(|e| e.kind),
        Some(Kind::Damaged)
    );
    assert_eq!(image(&s.0)?, before);
    Ok(())
}
