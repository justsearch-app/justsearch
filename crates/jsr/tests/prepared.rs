//! A prepared folder through the program as a user runs it: `text` gives the served text of
//! one place or of all, and `update` refreshes the folders an index records.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test-only file (rules.sh exempts crates/*/tests/)

use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("jsr-prepared-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p.canonicalize().unwrap())
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run<S: AsRef<OsStr>>(args: &[S]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(args)
        .output()
        .unwrap()
}

fn ok<S: AsRef<OsStr>>(args: &[S]) -> Vec<u8> {
    let o = run(args);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    o.stdout
}

fn code<S: AsRef<OsStr>>(args: &[S]) -> i32 {
    run(args).status.code().unwrap()
}

fn report<S: AsRef<OsStr>>(args: &[S]) -> Value {
    let out = String::from_utf8(ok(args)).unwrap();
    let line = out.lines().find_map(|l| l.strip_prefix("report ")).unwrap();
    parse(line)
}

fn rows(ix: &Path) -> Vec<Value> {
    String::from_utf8(ok(&[OsStr::new("text"), ix.as_os_str()]))
        .unwrap()
        .lines()
        .map(parse)
        .collect()
}

fn row<'a>(rows: &'a [Value], folder: &Path, path: &str) -> &'a Value {
    rows.iter()
        .find(|r| r["folder"].as_str() == folder.to_str() && r["path"].as_str() == Some(path))
        .unwrap_or_else(|| panic!("no row {path}"))
}

fn found(ix: &Path, q: &str) -> String {
    String::from_utf8(ok(&[
        OsStr::new("search"),
        ix.as_os_str(),
        OsStr::new(q),
        OsStr::new("--json"),
    ]))
    .unwrap()
}

/// `text` for one place: exit code, the bytes on standard output, standard error.
fn text_of(ix: &Path, folder: &Path, path: impl AsRef<OsStr>) -> (i32, Vec<u8>, String) {
    let o = run(&[
        OsStr::new("text"),
        ix.as_os_str(),
        folder.as_os_str(),
        path.as_ref(),
    ]);
    (
        o.status.code().unwrap(),
        o.stdout,
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn parse(line: &str) -> Value {
    serde_json::from_str(line).unwrap()
}

fn num(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or_else(|| panic!("{k}: {v}"))
}

/// Can this process be refused a file? Not when it runs with every permission.
#[cfg(unix)]
fn permissions_hold(dir: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("probe");
    fs::write(&p, "x").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).unwrap();
    let held = fs::read(&p).is_err();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
    fs::remove_file(&p).unwrap();
    held
}

#[test]
fn text_gives_served_bytes_and_names_what_a_place_lacks() {
    let t = Tmp::new("text");
    let (a, b, ix) = (t.0.join("a"), t.0.join("b"), t.0.join("ix"));
    fs::create_dir_all(a.join("sub")).unwrap();
    fs::create_dir(&b).unwrap();
    let raw = "Two  spaces, Capital!\r\nÄpfel.\n";
    fs::write(a.join("one.txt"), raw).unwrap();
    fs::write(a.join("sub/deep.txt"), "deepword").unwrap();
    fs::write(a.join("empty.txt"), "").unwrap();
    fs::write(a.join("unknown.zzz"), "opaque").unwrap();
    fs::write(a.join("bin.txt"), "readable first").unwrap();
    fs::write(b.join("one.txt"), "secondroot").unwrap();
    ok(&[
        OsStr::new("index"),
        a.as_os_str(),
        b.as_os_str(),
        ix.as_os_str(),
    ]);

    // Exact bytes, nothing added; the place's row with the commit on standard error.
    let (c, out, err) = text_of(&ix, &a, "one.txt");
    assert_eq!((c, out.as_slice()), (0, raw.as_bytes()), "{err}");
    let meta = parse(err.lines().next().unwrap());
    assert_eq!(meta["outcome"].as_str(), Some("full"));
    assert!(num(&meta, "commit") > 0 && meta["record"].as_str().is_some());
    assert_eq!(text_of(&ix, &a, "sub/deep.txt").1, b"deepword");
    assert_eq!(text_of(&ix, &b, "one.txt").1, b"secondroot");
    // An empty reading is served and empty; a file no reader takes serves nothing.
    let (c, out, _) = text_of(&ix, &a, "empty.txt");
    assert_eq!((c, out.len()), (0, 0));
    let (c, out, err) = text_of(&ix, &a, "unknown.zzz");
    assert_eq!((c, out.len()), (5, 0), "{err}");
    assert!(err.contains("no served text"), "{err}");
    let (c, out, err) = text_of(&ix, &a, "missing.txt");
    assert_eq!((c, out.len()), (1, 0));
    assert!(err.contains("not indexed"), "{err}");
    assert_eq!(text_of(&ix, &t.0.join("elsewhere"), "one.txt").0, 64);
    for bad in ["", "../a/one.txt", "./one.txt", "sub//deep.txt", "/one.txt"] {
        assert_eq!(text_of(&ix, &a, bad).0, 64, "{bad}");
    }
    // The folder as typed, with `.` and `..`, names the recorded folder.
    let typed = t.0.join("b/../a/.");
    assert_eq!(text_of(&ix, &typed, "one.txt").1, raw.as_bytes());

    // All places, each with the list row's fields, its text and one commit.
    let all = rows(&ix);
    assert_eq!(all.len(), 6);
    let commit = num(&all[0], "commit");
    assert!(all.iter().all(|r| num(r, "commit") == commit));
    assert_eq!(row(&all, &a, "one.txt")["text"].as_str(), Some(raw));
    assert_eq!(row(&all, &a, "empty.txt")["text"].as_str(), Some(""));
    assert!(row(&all, &a, "empty.txt")["record"].as_str().is_some());
    let unknown = row(&all, &a, "unknown.zzz");
    assert!(unknown["text"].is_null() && unknown["record"].is_null());
    assert_eq!(
        row(&all, &b, "one.txt")["text"].as_str(),
        Some("secondroot")
    );
    let list: Vec<_> = String::from_utf8(ok(&[OsStr::new("list"), ix.as_os_str()]))
        .unwrap()
        .lines()
        .map(parse)
        .filter(|r| r["type"].as_str() == Some("place"))
        .collect();
    assert_eq!(list.len(), all.len());
    for (l, r) in list.iter().zip(&all) {
        for (k, v) in l.as_object().unwrap() {
            assert_eq!(r.get(k), Some(v), "{k}");
        }
    }

    // A failed reading serves no text; a file that cannot be opened keeps serving its
    // previous text, and its row says why.
    fs::write(a.join("bin.txt"), b"abc\0def").unwrap();
    #[cfg(unix)]
    let refusable = permissions_hold(&t.0);
    #[cfg(unix)]
    if refusable {
        use std::os::unix::fs::PermissionsExt;
        fs::write(a.join("one.txt"), "changed and longer").unwrap();
        fs::set_permissions(a.join("one.txt"), fs::Permissions::from_mode(0o000)).unwrap();
    }
    ok(&[OsStr::new("update"), ix.as_os_str()]);
    let (c, _, err) = text_of(&ix, &a, "bin.txt");
    assert_eq!(c, 5, "{err}");
    assert!(err.contains("\"outcome\":\"failed "), "{err}");
    #[cfg(unix)]
    if refusable {
        use std::os::unix::fs::PermissionsExt;
        let (c, out, err) = text_of(&ix, &a, "one.txt");
        assert_eq!((c, out.as_slice()), (0, raw.as_bytes()), "{err}");
        assert!(err.contains("\"outcome\":\"unopened "), "{err}");
        assert!(found(&ix, "capital").contains("one.txt"));
        fs::set_permissions(a.join("one.txt"), fs::Permissions::from_mode(0o644)).unwrap();
    }

    // A folder that is gone is still named by its recorded path and keeps serving.
    fs::rename(&a, t.0.join("away")).unwrap();
    assert_eq!(text_of(&ix, &a, "sub/deep.txt").1, b"deepword");
    ok(&[OsStr::new("update"), ix.as_os_str()]);
    let (c, out, err) = text_of(&ix, &a, "sub/deep.txt");
    assert_eq!((c, out.as_slice()), (0, b"deepword".as_slice()), "{err}");
    assert!(err.contains("\"seen\":false"), "{err}");
    assert_eq!(code(&[OsStr::new("check"), ix.as_os_str()]), 0);
}

#[cfg(unix)]
#[test]
fn non_text_names_round_trip_through_text_and_search() {
    use std::os::unix::ffi::OsStrExt;
    let t = Tmp::new("native");
    let (a, ix) = (t.0.join("a"), t.0.join("ix"));
    fs::create_dir(&a).unwrap();
    let name = OsStr::from_bytes(b"n\xff.txt");
    fs::write(a.join(name), "nativepathtoken").unwrap();
    ok(&[OsStr::new("index"), a.as_os_str(), ix.as_os_str()]);
    let all = rows(&ix);
    assert_eq!(all[0]["path_hex"].as_str(), Some("6eff2e747874"));
    assert_eq!(all[0]["text"].as_str(), Some("nativepathtoken"));
    let hits = found(&ix, "nativepathtoken");
    assert!(hits.contains("\"path_hex\":\"6eff2e747874\""), "{hits}");
    assert!(!found(&ix, "nativepathtoken").is_empty());
    assert_eq!(text_of(&ix, &a, name).1, b"nativepathtoken");
}

#[test]
fn update_refreshes_recorded_folders() {
    let t = Tmp::new("update");
    let (a, b, ix) = (t.0.join("a"), t.0.join("b"), t.0.join("ix"));
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("same.txt"), "shared words").unwrap();
    fs::write(b.join("same.txt"), "other root").unwrap();
    fs::write(a.join("gone.txt"), "deletedword").unwrap();
    ok(&[
        OsStr::new("index"),
        a.as_os_str(),
        b.as_os_str(),
        ix.as_os_str(),
        OsStr::new("--commit-every"),
        OsStr::new("1"),
    ]);
    fs::write(b.join("same.txt"), "edited root").unwrap();
    fs::remove_file(a.join("gone.txt")).unwrap();
    fs::rename(a.join("same.txt"), a.join("moved.txt")).unwrap();
    fs::write(b.join("added.txt"), "addedword").unwrap();
    // Index options are taken as by `index`.
    let r = report(&[
        OsStr::new("update"),
        ix.as_os_str(),
        OsStr::new("--commit-every"),
        OsStr::new("1"),
        OsStr::new("--helpers"),
        OsStr::new("2"),
    ]);
    assert_eq!(num(&r, "readers_run"), 2);
    assert!(found(&ix, "deletedword").is_empty());
    assert!(found(&ix, "addedword").contains("added.txt"));
    assert!(found(&ix, "edited").contains("same.txt"));
    assert!(!found(&ix, "other").contains("same.txt"));
    let all = rows(&ix);
    assert_eq!(all.len(), 3);
    assert_eq!(
        row(&all, &a, "moved.txt")["text"].as_str(),
        Some("shared words")
    );
    assert_eq!(text_of(&ix, &b, "same.txt").1, b"edited root");
    assert_eq!(text_of(&ix, &a, "gone.txt").0, 1);
    assert_eq!(code(&[OsStr::new("check"), ix.as_os_str()]), 0);
}

#[test]
fn update_refuses_what_it_cannot_refresh_and_creates_nothing() {
    let t = Tmp::new("refusals");
    let (a, ix) = (t.0.join("a"), t.0.join("ix"));
    fs::create_dir(&a).unwrap();
    fs::write(a.join("x.txt"), "words").unwrap();
    // No index: nothing is made, also in an empty folder.
    let absent = t.0.join("absent");
    assert_eq!(code(&[OsStr::new("update"), absent.as_os_str()]), 1);
    assert!(!absent.exists());
    let empty = t.0.join("empty");
    fs::create_dir(&empty).unwrap();
    assert_eq!(code(&[OsStr::new("update"), empty.as_os_str()]), 1);
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    ok(&[OsStr::new("index"), a.as_os_str(), ix.as_os_str()]);
    let before: Vec<_> = fs::read_dir(&ix)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    // Folders come from the index.
    assert_eq!(
        code(&[OsStr::new("update"), a.as_os_str(), ix.as_os_str()]),
        64
    );
    // `--from` is no longer an option, for either command, and nothing is touched.
    let new = t.0.join("new");
    for args in [
        &[OsStr::new("update"), ix.as_os_str()][..],
        &[OsStr::new("index"), a.as_os_str(), new.as_os_str()],
    ] {
        let mut args = args.to_vec();
        args.extend([OsStr::new("--from"), ix.as_os_str()]);
        assert_eq!(code(&args), 64);
    }
    assert!(!new.exists());
    assert_eq!(code(&[OsStr::new("update")]), 64);
    // A busy writer: refused before any folder is looked at; readers keep reading.
    let lock = fs::File::options()
        .write(true)
        .open(ix.join("writer-lock"))
        .unwrap();
    lock.try_lock().unwrap();
    fs::write(a.join("x.txt"), "changed while busy").unwrap();
    assert_eq!(code(&[OsStr::new("update"), ix.as_os_str()]), 3);
    assert_eq!(text_of(&ix, &a, "x.txt").1, b"words");
    // Closing alone leaves it held by a process another test is just starting.
    lock.unlock().unwrap();
    let after: Vec<_> = fs::read_dir(&ix)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(before, after);
    // An index whose folders were all dropped has nothing to refresh.
    ok(&[OsStr::new("drop"), a.as_os_str(), ix.as_os_str()]);
    assert_eq!(code(&[OsStr::new("update"), ix.as_os_str()]), 1);
}

#[cfg(unix)]
#[test]
fn update_does_not_follow_a_recorded_folder_that_now_leads_elsewhere() {
    let t = Tmp::new("swapped");
    let (r, other, ix) = (t.0.join("r"), t.0.join("other"), t.0.join("ix"));
    fs::create_dir(&r).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(r.join("s.txt"), "rootonly").unwrap();
    fs::write(other.join("s.txt"), "otherword").unwrap();
    fs::write(other.join("more.txt"), "otherword").unwrap();
    ok(&[OsStr::new("index"), r.as_os_str(), ix.as_os_str()]);
    // The folder itself, and then a folder above it, replaced by a link to another place.
    fs::rename(&r, t.0.join("r.old")).unwrap();
    std::os::unix::fs::symlink(&other, &r).unwrap();
    let rep = report(&[OsStr::new("update"), ix.as_os_str()]);
    assert_eq!(num(&rep, "readers_run"), 0);
    assert!(found(&ix, "otherword").is_empty());
    let (c, out, err) = text_of(&ix, &r, "s.txt");
    assert_eq!((c, out.as_slice()), (0, b"rootonly".as_slice()), "{err}");
    assert!(err.contains("\"seen\":false"), "{err}");
    assert_eq!(rows(&ix).len(), 1);

    let (up, ix2) = (t.0.join("up"), t.0.join("ix2"));
    fs::create_dir_all(up.join("inner")).unwrap();
    fs::write(up.join("inner/s.txt"), "inneronly").unwrap();
    let inner = up.join("inner");
    ok(&[OsStr::new("index"), inner.as_os_str(), ix2.as_os_str()]);
    let elsewhere = t.0.join("elsewhere");
    fs::create_dir_all(elsewhere.join("inner")).unwrap();
    fs::write(elsewhere.join("inner/s.txt"), "otherword").unwrap();
    fs::rename(&up, t.0.join("up.old")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &up).unwrap();
    ok(&[OsStr::new("update"), ix2.as_os_str()]);
    assert!(found(&ix2, "otherword").is_empty());
    assert_eq!(text_of(&ix2, &inner, "s.txt").1, b"inneronly");
    assert_eq!(code(&[OsStr::new("check"), ix2.as_os_str()]), 0);
}

#[test]
fn update_refuses_an_index_moved_into_its_folder() {
    let t = Tmp::new("overlap");
    let (r, ix) = (t.0.join("r"), t.0.join("ix"));
    fs::create_dir(&r).unwrap();
    fs::write(r.join("s.txt"), "words").unwrap();
    ok(&[OsStr::new("index"), r.as_os_str(), ix.as_os_str()]);
    let inside = r.join("ix");
    fs::rename(&ix, &inside).unwrap();
    assert_eq!(code(&[OsStr::new("update"), inside.as_os_str()]), 64);
    assert_eq!(text_of(&inside, &r, "s.txt").1, b"words");
}

#[cfg(unix)]
#[test]
fn update_keeps_the_places_of_an_unreadable_folder() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new("unreadable");
    if !permissions_hold(&t.0) {
        return;
    }
    let (a, b, ix) = (t.0.join("a"), t.0.join("b"), t.0.join("ix"));
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("x.txt"), "keptword").unwrap();
    fs::write(b.join("y.txt"), "first").unwrap();
    ok(&[
        OsStr::new("index"),
        a.as_os_str(),
        b.as_os_str(),
        ix.as_os_str(),
    ]);
    fs::set_permissions(&a, fs::Permissions::from_mode(0o000)).unwrap();
    fs::write(b.join("y.txt"), "second").unwrap();
    let r = report(&[OsStr::new("update"), ix.as_os_str()]);
    fs::set_permissions(&a, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(num(&r, "readers_run"), 1);
    assert!(found(&ix, "keptword").contains("x.txt"));
    assert_eq!(text_of(&ix, &b, "y.txt").1, b"second");
    assert_eq!(text_of(&ix, &a, "x.txt").1, b"keptword");
}

/// A first run over several new folders that stops at its first commit has recorded all of
/// them, so `update` alone finishes it.
#[test]
fn an_interrupted_first_run_records_every_new_folder() {
    let t = Tmp::new("first-run");
    let (a, b, c) = (t.0.join("a"), t.0.join("b"), t.0.join("c"));
    for (folder, word) in [(&a, "aword"), (&b, "bword"), (&c, "cword")] {
        fs::create_dir(folder).unwrap();
        for n in 0..3 {
            fs::write(folder.join(format!("{n}.txt")), format!("{word} {n}")).unwrap();
        }
    }
    for stop in 1.. {
        let ix = t.0.join(format!("ix{stop}"));
        let o = run(&[
            OsStr::new("index"),
            a.as_os_str(),
            b.as_os_str(),
            c.as_os_str(),
            ix.as_os_str(),
            OsStr::new("--commit-every"),
            OsStr::new("1"),
            OsStr::new("--stop-after-disk-ops"),
            OsStr::new(&stop.to_string()),
        ]);
        assert!(
            o.status.code() == Some(99),
            "no commit before the run ended"
        );
        let listed = run(&[OsStr::new("list"), ix.as_os_str()]);
        if listed.status.code() != Some(0) || listed.stdout.is_empty() {
            continue;
        }
        let folders = String::from_utf8(listed.stdout)
            .unwrap()
            .lines()
            .filter(|l| l.contains("\"type\":\"folder\""))
            .count();
        assert_eq!(folders, 3, "the first commit records every new folder");
        ok(&[OsStr::new("update"), ix.as_os_str()]);
        for word in ["aword", "bword", "cword"] {
            assert_eq!(found(&ix, word).lines().count(), 3, "{word}");
        }
        assert_eq!(code(&[OsStr::new("check"), ix.as_os_str()]), 0);
        return;
    }
}

/// A live name is resolved as the system resolves it, as `index` resolves it; an exact
/// recorded name (a hit's folder) names its folder, also when it is gone.
#[cfg(unix)]
#[test]
fn text_names_a_folder_as_index_and_the_system_do() {
    let t = Tmp::new("names");
    let (lexical, resolved, target) = (t.0.join("a"), t.0.join("other/a"), t.0.join("other/sub"));
    for p in [&lexical, &resolved, &target] {
        fs::create_dir_all(p).unwrap();
    }
    fs::create_dir(t.0.join("real")).unwrap();
    std::os::unix::fs::symlink(&target, t.0.join("link")).unwrap();
    fs::write(lexical.join("same.txt"), "lexicalbody").unwrap();
    fs::write(resolved.join("same.txt"), "resolvedbody").unwrap();
    let ix = t.0.join("ix");
    let alias = t.0.join("link/../a");
    ok(&[
        OsStr::new("index"),
        lexical.as_os_str(),
        alias.as_os_str(),
        ix.as_os_str(),
    ]);
    assert_eq!(text_of(&ix, &alias, "same.txt").1, b"resolvedbody");
    assert_eq!(
        text_of(&ix, &t.0.join("real/../a"), "same.txt").1,
        b"lexicalbody"
    );
    for (folder, body) in [(&lexical, "lexicalbody"), (&resolved, "resolvedbody")] {
        let hits: Vec<Value> = found(&ix, body).lines().map(parse).collect();
        let hit = Path::new(hits[0]["folder"].as_str().unwrap());
        assert_eq!(hit, folder.as_path());
        assert_eq!(text_of(&ix, hit, "same.txt").1, body.as_bytes());
    }
    // Both gone: the exact names still serve. A name with `..` that the system cannot
    // resolve now is not guessed from its text, through a link or not.
    fs::rename(&lexical, t.0.join("a.away")).unwrap();
    fs::rename(&resolved, t.0.join("other/a.away")).unwrap();
    assert_eq!(text_of(&ix, &lexical, "same.txt").1, b"lexicalbody");
    assert_eq!(text_of(&ix, &resolved, "same.txt").1, b"resolvedbody");
    for name in [alias, t.0.join("real/../a")] {
        let (c, _, err) = text_of(&ix, &name, "same.txt");
        assert_eq!(c, 64, "{err}");
        assert!(err.contains("by its recorded path"), "{err}");
    }
}

/// An index moved into its folder is refused before the writer's recovery: also a generation
/// left behind by a reader that has since ended stays, byte for byte.
#[test]
fn a_refused_update_keeps_a_stale_generation() {
    use std::io::{BufRead, Write};
    let t = Tmp::new("stale");
    let (r, ix) = (t.0.join("r"), t.0.join("ix"));
    fs::create_dir(&r).unwrap();
    fs::write(r.join("keep.txt"), "keepbody").unwrap();
    ok(&[OsStr::new("index"), r.as_os_str(), ix.as_os_str()]);
    let mut reader = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args([OsStr::new("search"), ix.as_os_str(), OsStr::new("-")])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = reader.stdin.take().unwrap();
    writeln!(stdin, "keepbody").unwrap();
    let mut line = String::new();
    std::io::BufReader::new(reader.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("keep.txt"), "{line}");
    fs::write(r.join("keep.txt"), "replacementbody").unwrap();
    ok(&[OsStr::new("index"), r.as_os_str(), ix.as_os_str()]);
    drop(stdin);
    assert!(reader.wait().unwrap().success());
    let inside = r.join("ix");
    fs::rename(&ix, &inside).unwrap();
    let snapshot = |dir: &Path| -> Vec<(PathBuf, Vec<u8>)> {
        let mut files: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_file())
            .map(|p| {
                let bytes = fs::read(&p).unwrap();
                (p, bytes)
            })
            .collect();
        files.sort();
        files
    };
    let before = snapshot(&inside);
    let commits = before
        .iter()
        .filter(|(p, _)| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("commit-")
        })
        .count();
    assert!(commits >= 2, "no stale generation: {before:?}");
    let o = run(&[OsStr::new("update"), inside.as_os_str()]);
    assert_eq!(o.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&o.stderr).contains("overlap"));
    assert_eq!(snapshot(&inside), before);
}

/// Folder and index arguments given relative to the working folder are recorded as the system
/// resolves them, walked, refreshed and named again by the same relative spelling.
#[test]
fn relative_folder_arguments_are_indexed_and_refreshed() {
    let t = Tmp::new("relative");
    fs::create_dir_all(t.0.join("docs/sub")).unwrap();
    fs::write(t.0.join("docs/sub/r.txt"), "relativeword").unwrap();
    let here = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_jsr"))
            .args(args)
            .current_dir(&t.0)
            .output()
            .unwrap()
    };
    assert_eq!(here(&["index", "docs", "ix"]).status.code(), Some(0));
    fs::write(t.0.join("docs/added.txt"), "addedrelative").unwrap();
    assert_eq!(here(&["update", "ix"]).status.code(), Some(0));
    let all = rows(&t.0.join("ix"));
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|r| r["seen"] == true));
    let o = here(&["text", "ix", "docs", "sub/r.txt"]);
    assert_eq!(
        (o.status.code(), o.stdout.as_slice()),
        (Some(0), b"relativeword".as_slice())
    );
    assert!(found(&t.0.join("ix"), "addedrelative").contains("added.txt"));
}

/// An ordinary folder put in the place of a recorded one, between runs, is the folder the next
/// run reads; with sizes and times restored, `--fingerprint-all` finds its changed bodies.
#[test]
fn the_next_update_reads_an_ordinary_replacement() {
    let t = Tmp::new("replaced");
    let (r, other, ix) = (t.0.join("r"), t.0.join("other"), t.0.join("ix"));
    fs::create_dir_all(r.join("sub")).unwrap();
    fs::create_dir_all(other.join("sub")).unwrap();
    let stamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let put = |path: PathBuf, body: &str| {
        fs::write(&path, body).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
    };
    put(r.join("sub/a.txt"), "originalbody");
    put(other.join("sub/a.txt"), "replacedbody");
    put(other.join("sub/new.txt"), "addedbody");
    ok(&[OsStr::new("index"), r.as_os_str(), ix.as_os_str()]);
    fs::rename(&r, t.0.join("r.old")).unwrap();
    fs::rename(&other, &r).unwrap();
    // Same size and time: an ordinary update keeps the reading, the new file is read.
    ok(&[OsStr::new("update"), ix.as_os_str()]);
    assert_eq!(text_of(&ix, &r, "sub/a.txt").1, b"originalbody");
    assert_eq!(text_of(&ix, &r, "sub/new.txt").1, b"addedbody");
    ok(&[
        OsStr::new("update"),
        ix.as_os_str(),
        OsStr::new("--fingerprint-all"),
    ]);
    assert_eq!(text_of(&ix, &r, "sub/a.txt").1, b"replacedbody");
    assert!(found(&ix, "originalbody").is_empty());
    assert_eq!(code(&[OsStr::new("check"), ix.as_os_str()]), 0);
}
