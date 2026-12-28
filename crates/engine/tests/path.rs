//! Engine preservation, admission and snapshot checks, using generated input and a private disk.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{
    Bounds, Engine, Folder, Index, Options, Place, Result, Source, SourceEvent, SourceFile, decide,
    helper::{Answer, HelperResult},
};
use jsr_store::{disk::Disk, memory::MemoryDisk};
use std::{path::PathBuf, sync::Arc};

fn place() -> Place {
    Place {
        reader_record: Vec::new(),
        recognition: Default::default(),
        size: 5,
        mtime: 1,
        kind: "text".into(),
        outcome: "waiting".into(),
        seen: true,
        again: false,
        tries: 0,
        deaths: 0,
        attempt: String::new(),
        attempted_fingerprint: Vec::new(),
        served: None,
        waiting_since: 0,
    }
}
#[test]
fn retry_and_bound_decisions() {
    let mut p = place();
    let b = Bounds::default();
    assert_eq!(
        decide::action(Some(&p), 5, 1, false, "text:1", &b),
        decide::Action::Retry
    );
    p.attempt = format!("text:1;{};ms={}", b.key(), b.ms);
    assert_eq!(
        decide::action(Some(&p), 5, 1, false, "text:1", &b),
        decide::Action::Retry
    );
    p.outcome = "full".into();
    assert_eq!(
        decide::action(Some(&p), 5, 1, false, "text:1", &b),
        decide::Action::Keep
    );
    assert_eq!(
        decide::action(Some(&p), 6, 1, false, "text:1", &b),
        decide::Action::Fingerprint
    );
    assert!(decide::recent(1, 2_000_000_001));
    assert!(!decide::recent(1, 2_000_000_002));
    let taken = |result, p: &mut Place| match decide::helper_outcome(result, p) {
        decide::Taken::Place(outcome) => (outcome, false),
        decide::Taken::Answer(answer) => (answer.outcome().unwrap().to_owned(), true),
    };
    let mut died = place();
    assert_eq!(
        taken(HelperResult::Died, &mut died),
        ("waiting".into(), false)
    );
    assert_eq!(taken(HelperResult::Died, &mut died), ("died".into(), true));
    let mut slow = place();
    assert_eq!(
        taken(HelperResult::Timeout, &mut slow),
        ("waiting".into(), false)
    );
    assert_eq!(
        taken(HelperResult::Timeout, &mut slow),
        ("waiting".into(), false)
    );
    assert_eq!(
        taken(HelperResult::Timeout, &mut slow),
        ("failed time bound".into(), false)
    );
    assert!(!decide::serves("text", "cut chars", "chars=3", &b));
    assert!(decide::serves("text", "full", "chars=3", &b));
}

#[test]
fn died_serves_when_no_bound_is_raised() {
    let old = Bounds::default();
    assert!(decide::serves("text", "died", &old.key(), &old));
    let lower = Bounds {
        chars: old.chars - 1,
        file_bytes: old.file_bytes - 1,
        memory_bytes: old.memory_bytes - 1,
        ..old.clone()
    };
    assert!(
        decide::serves("text", "died", &old.key(), &lower),
        "lower bounds must reuse died"
    );
    for raised in [
        Bounds {
            chars: old.chars + 1,
            ..lower.clone()
        },
        Bounds {
            file_bytes: old.file_bytes + 1,
            ..lower.clone()
        },
        Bounds {
            memory_bytes: old.memory_bytes + 1,
            ..lower.clone()
        },
    ] {
        assert!(!decide::serves("text", "died", &old.key(), &raised));
    }
    for invalid in [
        "",
        "chars=garbage",
        "chars=999999999",
        "chars=1;file-bytes=2;memory-bytes=bad",
    ] {
        assert!(!decide::serves("text", "died", invalid, &lower));
    }
}

#[test]
fn folder_history_cannot_order_listing_or_ties() {
    let data = || Data {
        files: vec![("a.txt", "common", 1), ("z.txt", "common", 1)],
        incomplete: false,
    };
    let roots = [PathBuf::from("a-root"), PathBuf::from("z-root")];
    let build = |history: Vec<Vec<PathBuf>>| {
        let disk = Arc::new(MemoryDisk::new());
        let mut e = Engine::on_disk(
            disk.clone(),
            Options {
                now: Some(10_000_000_000),
                ..Options::default()
            },
        )
        .unwrap();
        for request in history {
            e.run(&request, &data(), &mut std::io::sink()).unwrap();
        }
        (e, disk)
    };
    let (fresh, fd) = build(vec![roots.to_vec()]);
    let expected = index(&fresh, &fd);
    let mut listing = Vec::new();
    expected.list(&mut listing).unwrap();
    let mut dump = Vec::new();
    expected.dump(&mut dump).unwrap();
    let hits = |ix: &Index, limit| {
        ix.search("common", limit)
            .unwrap()
            .into_iter()
            .map(|h| (h.folder, h.path, h.score))
            .collect::<Vec<_>>()
    };
    // Equal scores: by path inside the folder first, then by the folder's path.
    let order: Vec<_> = hits(&expected, 4)
        .into_iter()
        .map(|(folder, path, _)| (path, folder))
        .collect();
    let pair = |path: &str, folder: &str| (path.to_owned(), folder.to_owned());
    assert_eq!(
        order,
        [
            pair("a.txt", "a-root"),
            pair("a.txt", "z-root"),
            pair("z.txt", "a-root"),
            pair("z.txt", "z-root")
        ]
    );
    let dumped: Vec<_> = String::from_utf8(dump.clone())
        .unwrap()
        .lines()
        .map(|l| l.contains("\"path\":\"a.txt\""))
        .collect();
    assert_eq!(
        dumped,
        [true, true, false, false],
        "the dump is in order of path"
    );
    for history in [
        vec![vec![roots[1].clone()], roots.to_vec()],
        vec![vec![roots[0].clone()], vec![roots[1].clone()]],
        vec![roots.iter().rev().cloned().collect()],
    ] {
        let (mut e, d) = build(history);
        for readded in [false, true] {
            if readded {
                e.drop_folder(&roots[..1], &mut std::io::sink()).unwrap();
                e.run(&roots, &data(), &mut std::io::sink()).unwrap();
            }
            let ix = index(&e, &d);
            let mut got = Vec::new();
            ix.list(&mut got).unwrap();
            assert_eq!(got, listing, "listing must follow folder paths");
            let mut got = Vec::new();
            ix.dump(&mut got).unwrap();
            assert_eq!(got, dump);
            for limit in [1, 2, 3, 4] {
                assert_eq!(
                    hits(&ix, limit),
                    hits(&expected, limit),
                    "ties must follow folder paths before limiting"
                );
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn opening_a_listed_file_rejects_swapped_links() {
    use jsr_engine::{FolderSource, Input};
    use std::fs;
    use std::os::unix::fs::symlink;
    let tmp = std::env::temp_dir().join(format!("jsr-open-swaps-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let tmp = tmp.canonicalize().unwrap();
    fs::create_dir(tmp.join("docs")).unwrap();
    fs::create_dir(tmp.join("outside")).unwrap();
    fs::write(tmp.join("outside/a.txt"), "secretpayload").unwrap();
    let folder = Folder {
        id: 1,
        path: tmp.join("docs").as_os_str().as_encoded_bytes().to_vec(),
        seen: true,
        complete: true,
    };
    for parent in [false, true] {
        let path = if parent { "sub/a.txt" } else { "a.txt" };
        if parent {
            fs::create_dir(tmp.join("docs/sub")).unwrap();
        }
        let listed = tmp.join("docs").join(path);
        fs::write(&listed, "safe").unwrap();
        let events = FolderSource
            .events(&folder, &Options::default())
            .unwrap()
            .collect::<Result<Vec<_>>>()
            .unwrap();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, SourceEvent::File(f) if f.path == path.as_bytes()))
        );
        assert!(matches!(
            FolderSource.open(&folder, path.as_bytes()).unwrap(),
            Input::File(_)
        ));
        if parent {
            fs::rename(tmp.join("docs/sub"), tmp.join("docs/original")).unwrap();
            symlink(tmp.join("outside"), tmp.join("docs/sub")).unwrap();
        } else {
            fs::remove_file(&listed).unwrap();
            symlink(tmp.join("outside/a.txt"), &listed).unwrap();
        }
        assert!(
            FolderSource.open(&folder, path.as_bytes()).is_err(),
            "a swapped link must be unopened"
        );
        fs::remove_file(if parent { tmp.join("docs/sub") } else { listed }).unwrap();
    }
    fs::remove_dir_all(tmp).unwrap();
}
#[test]
fn helper_frames_are_exact_and_bounded() {
    let b = Bounds {
        chars: 5,
        ..Bounds::default()
    };
    let a = Answer {
        parts: vec![
            ("field-title".into(), b"title".to_vec()),
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), b"alpha".to_vec()),
        ],
    };
    let wire = a.wire().unwrap();
    assert_eq!(Answer::parse("text", &wire, &b).unwrap(), a);
    for n in 0..wire.len() {
        if ![20, 40].contains(&n) {
            let _ = Answer::parse("text", &wire[..n], &b);
        }
    }
    let mut extra = wire.clone();
    extra.push(0);
    assert!(Answer::parse("text", &extra, &b).is_err());
    assert!(
        Answer::parse(
            "text",
            &wire,
            &Bounds {
                chars: 4,
                ..b.clone()
            }
        )
        .is_err()
    );
    let duplicate = Answer {
        parts: vec![
            ("outcome".into(), b"full".to_vec()),
            ("outcome".into(), b"full".to_vec()),
        ],
    };
    assert!(Answer::parse("text", &duplicate.wire().unwrap(), &b).is_err());
}
struct Data {
    files: Vec<(&'static str, &'static str, i128)>,
    incomplete: bool,
}
impl Source for Data {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        let mut v: Vec<_> = self
            .files
            .iter()
            .map(|(path, text, mtime)| {
                SourceEvent::File(SourceFile {
                    path: path.as_bytes().to_vec(),
                    size: text.len() as u64,
                    mtime: *mtime,
                })
            })
            .collect();
        if self.incomplete {
            v.insert(0, SourceEvent::Incomplete(b"a".to_vec()));
        }
        Ok(Box::new(v.into_iter().map(Ok)))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<jsr_engine::Input> {
        let (_, text, _) = self
            .files
            .iter()
            .find(|(name, _, _)| name.as_bytes() == path)
            .ok_or(std::io::ErrorKind::NotFound)?;
        Ok(jsr_engine::Input::Generated(text.as_bytes().to_vec()))
    }
}
fn index(e: &Engine, d: &Arc<MemoryDisk>) -> Index {
    Index::reader(jsr_store::Reader::open(d.clone(), e.options.store()).unwrap()).unwrap()
}
fn run(e: &mut Engine, data: Data) {
    e.run(&[PathBuf::from("root")], &data, &mut std::io::sink())
        .unwrap();
}
#[test]
fn snapshots_reuse_replace_unsee_and_forget() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![("a/old.txt", "alpha uniqueold", 1), ("z.txt", "beta", 1)],
            incomplete: false,
        },
    );
    let before = index(&e, &d);
    run(
        &mut e,
        Data {
            files: vec![("a/old.txt", "bravo new", 2), ("z.txt", "beta", 1)],
            incomplete: false,
        },
    );
    assert_eq!(before.search("uniqueold", 10).unwrap().len(), 1);
    assert!(index(&e, &d).search("uniqueold", 10).unwrap().is_empty());
    assert_eq!(index(&e, &d).search("bravo", 10).unwrap().len(), 1);
    run(
        &mut e,
        Data {
            files: vec![],
            incomplete: false,
        },
    );
    assert_eq!(index(&e, &d).search("bravo", 10).unwrap().len(), 1);
    assert!(index(&e, &d).coverage().contains("\"folders_not_seen\":1"));
    run(
        &mut e,
        Data {
            files: vec![("z.txt", "beta", 1)],
            incomplete: false,
        },
    );
    assert!(e.summary.held_records >= 2);
    let (_, _, held) = e.forget().unwrap();
    assert!(held > 0);
    drop(before);
    assert_eq!(e.forget().unwrap().2, 0);
    index(&e, &d).check().unwrap();
    let _ = d.stats().unwrap();
}
#[test]
fn incomplete_subtree_survives_later_sibling() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![("a/kept.txt", "alpha", 1), ("z.txt", "beta", 1)],
            incomplete: false,
        },
    );
    run(
        &mut e,
        Data {
            files: vec![("z.txt", "beta", 1)],
            incomplete: true,
        },
    );
    assert_eq!(index(&e, &d).search("alpha", 10).unwrap().len(), 1);
}

#[test]
fn copies_and_moves_reuse_even_within_a_batch() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![("a.txt", "alpha", 1), ("b.txt", "alpha", 1)],
            incomplete: false,
        },
    );
    assert_eq!(e.readers_run, 1);
    e.readers_run = 0;
    run(
        &mut e,
        Data {
            files: vec![("b.txt", "alpha", 1), ("moved.txt", "alpha", 1)],
            incomplete: false,
        },
    );
    assert_eq!(e.readers_run, 0);
    assert_eq!(index(&e, &d).search("alpha", 10).unwrap().len(), 2);
}
#[test]
fn waiting_coverage_is_exact() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(d.clone(), Options::default()).unwrap();
    let p = place();
    let mut summary = jsr_engine::Summary::default();
    summary.change(None, Some(&p)).unwrap();
    e.writer.put(b"summary", &summary.encode()).unwrap();
    e.writer.commit().unwrap();
    assert!(index(&e, &d).coverage().contains("\"waiting\":1"));
}
#[test]
fn query_limits_and_phrase_rules() {
    // Exercise the public query path against many words and a phrase using real pieces.
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![
                ("a.txt", "alpha beta gamma", 1),
                ("b.txt", "alpha gamma beta", 1),
                ("unknown.xyz", "alpha", 1),
            ],
            incomplete: false,
        },
    );
    let ix = index(&e, &d);
    assert_eq!(ix.summary.documents, 2);
    assert_eq!(
        ix.search("\"alpha beta\"", 10)
            .unwrap()
            .iter()
            .map(|h| h.path.as_str())
            .collect::<Vec<_>>(),
        ["a.txt"]
    );
    // Beyond 32 distinct words the most telling 32 are searched: words in no text come last,
    // so the 33rd word is no longer dropped for its place. Only the first 256 distinct words
    // are candidates: the 257th is dropped wherever it stands.
    let missing = |count: usize| {
        (0..count)
            .map(|n| format!("missing{n}"))
            .collect::<Vec<_>>()
            .join(" ")
            + " alpha"
    };
    assert_eq!(ix.search(&missing(32), 10).unwrap().len(), 2);
    assert_eq!(ix.search(&missing(255), 10).unwrap().len(), 2);
    assert!(ix.search(&missing(256), 10).unwrap().is_empty());
}

#[test]
fn long_questions_choose_telling_words() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![
                (
                    "a.txt",
                    "w00 w01 w02 w03 w04 w05 w06 w07 w08 w09 w10 w11 w12 w13 w14 w15 w16 w17 w18 w19 w20 w21 w22 w23 w24 w25 w26 w27 w28 w29 w30 w31",
                    1,
                ),
                ("b.txt", "late other", 1),
                (
                    "c.txt",
                    "w00 w01 w02 w03 w04 w05 w06 w07 w08 w09 w10 w11 w12 w13 w14 w15 w16 w17 w18 w19 w20 w21 w22 w23 w24 w25 w26 w27 w28 w29 w30 w31",
                    1,
                ),
                ("empty.txt", "", 1),
            ],
            incomplete: false,
        },
    );
    let ix = index(&e, &d);
    let words: Vec<_> = (0..32).map(|n| format!("w{n:02}")).collect();
    let signature = |q: &str| {
        ix.search(q, 10)
            .unwrap()
            .into_iter()
            .map(|h| (h.path, h.score))
            .collect::<Vec<_>>()
    };
    // N=4, common df=2 gives ln(2), late df=1 gives ln(10/3).
    // All common words tie, so w31 loses its place to late.
    let q = format!("{} late", words.join(" "));
    let chosen = format!("{} late", words[..31].join(" "));
    assert_eq!(signature(&q), signature(&chosen));
    assert!(signature(&q).iter().any(|(p, _)| p == "b.txt"));
    // Repeating a word affects its selection weight, never its score contribution.
    let repeated = format!("{} late other w31 w31", words.join(" "));
    let chosen = format!("{} w31 late other", words[..29].join(" "));
    assert_eq!(signature(&repeated), signature(&chosen));
    // A closed phrase reserves both words, including a common word at the cutoff.
    let quoted = format!("{} late \"w30 w31\"", words.join(" "));
    let chosen = format!("{} \"w30 w31\" late", words[..29].join(" "));
    assert_eq!(signature(&quoted), signature(&chosen));
    // The last candidate can win; the following distinct word is never considered.
    let prefix = (0..255)
        .map(|n| format!("absent{n}"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(signature(&format!("{prefix} late")), signature("late"));
    assert!(signature(&format!("{prefix} absent255 late late late")).is_empty());
}

#[test]
fn helper_title_survives_the_process_boundary() {
    // The generated helper speaks the actual wire protocol and opens no input path.
    let tmp = std::env::temp_dir().join(format!("jsr-title-test-{}", std::process::id()));
    std::fs::write(&tmp, b"input").unwrap();
    let mut input = std::fs::File::open(&tmp).unwrap();
    let code = "import sys,struct; [(sys.stdout.buffer.write(bytes([len(n)])+n+struct.pack('<Q',len(v))+v)) for n,v in [(b'field-title',b'a title'),(b'outcome',b'full'),(b'text',b'alpha')]]";
    let command = vec!["python3".into(), "-c".into(), code.into()];
    let result = jsr_engine::helper::run(&mut input, "text", &command, &Bounds::default()).unwrap();
    std::fs::remove_file(tmp).unwrap();
    let HelperResult::Answer(a) = result else {
        panic!("valid helper failed")
    };
    assert_eq!(a.title().unwrap(), Some("a title"));
}

#[test]
fn changed_during_read_is_not_a_version() {
    assert!(!decide::stable((5, 1), (6, 1)));
    assert!(!decide::stable((5, 1), (5, 2)));
    assert!(decide::stable((5, 1), (5, 1)));
}
#[test]
fn nested_folders_are_refused_before_open() {
    let tmp = std::env::temp_dir().join(format!("jsr-nested-test-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("docs/sub")).unwrap();
    assert!(
        jsr_engine::canonical_folders(&[tmp.join("docs"), tmp.join("docs/sub")], &tmp.join("ix"))
            .is_err()
    );
    assert!(
        jsr_engine::canonical_folders(&[tmp.join("docs"), tmp.join("docs")], &tmp.join("ix"))
            .is_err()
    );
    std::fs::remove_dir_all(tmp).unwrap();
}
#[cfg(unix)]
#[test]
fn links_never_become_places() {
    let tmp = std::env::temp_dir().join(format!("jsr-link-test-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("docs")).unwrap();
    std::fs::write(tmp.join("docs/a.txt"), "alpha").unwrap();
    std::os::unix::fs::symlink("a.txt", tmp.join("docs/link.txt")).unwrap();
    let folder = Folder {
        id: 1,
        path: tmp.join("docs").as_os_str().as_encoded_bytes().to_vec(),
        seen: false,
        complete: false,
    };
    let events = jsr_engine::FolderSource
        .events(&folder, &Options::default())
        .unwrap()
        .collect::<Result<Vec<_>>>()
        .unwrap();
    std::fs::remove_dir_all(tmp).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, SourceEvent::File(_)))
            .count(),
        1
    );
}

#[test]
fn forget_retains_all_reader_versions_of_present_content() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![("one.txt", "alpha", 1)],
            incomplete: false,
        },
    );
    e.options.maker = Some("second reader".into());
    run(
        &mut e,
        Data {
            files: vec![("one.txt", "alpha", 1)],
            incomplete: false,
        },
    );
    assert_eq!(e.summary.held_records, 0);
    let records = e.writer.reader().record_keys(b"").unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(e.forget().unwrap().0, 0);
    assert_eq!(e.writer.reader().record_keys(b"").unwrap(), records);
}

#[test]
fn a_later_nested_root_is_refused_without_changing_the_index() {
    let tmp = std::env::temp_dir().join(format!("jsr-recorded-root-test-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("docs/sub")).unwrap();
    let index_path = tmp.join("ix");
    let root = tmp.join("docs").canonicalize().unwrap();
    let mut e = Engine::open(
        &index_path,
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    e.run(
        &[root],
        &Data {
            files: vec![("a.txt", "alpha", 1)],
            incomplete: false,
        },
        &mut std::io::sink(),
    )
    .unwrap();
    drop(e);
    let before = std::fs::read_dir(&index_path)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect::<std::collections::BTreeSet<_>>();
    assert!(jsr_engine::canonical_folders(&[tmp.join("docs/sub")], &index_path).is_err());
    let after = std::fs::read_dir(&index_path)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(before, after);
    std::fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn portioned_merges_equal_a_fresh_piece() {
    let source = jsr_engine::GeneratedSource {
        files: 81,
        changed: 0,
    };
    let folder = [PathBuf::from("root")];
    let disk = Arc::new(MemoryDisk::new());
    let options = Options {
        small: true,
        commit_every: 3,
        walk_batch: 7,
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(disk.clone(), options).unwrap();
    engine.run(&folder, &source, &mut std::io::sink()).unwrap();
    let merged = index(&engine, &disk);
    merged.check().unwrap();
    assert!(merged.reader.pieces().unwrap().len() <= 2);
    let fresh_disk = Arc::new(MemoryDisk::new());
    let mut fresh = Engine::on_disk(
        fresh_disk.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    fresh.run(&folder, &source, &mut std::io::sink()).unwrap();
    for query in ["alpha", "generated", "\"generated 00000001\""] {
        let answer = |i: &Index| {
            i.search(query, 10)
                .unwrap()
                .into_iter()
                .map(|h| (h.path, h.score))
                .collect::<Vec<_>>()
        };
        assert_eq!(answer(&merged), answer(&index(&fresh, &fresh_disk)));
    }
}

#[test]
fn no_text_notes_can_preserve_whitespace_within_the_text_budget() {
    let notes = vec![b' '; 1_048_577];
    let answer = Answer {
        parts: vec![
            ("notes".into(), notes.clone()),
            ("outcome".into(), b"no-text".to_vec()),
        ],
    };
    let bounds = Bounds {
        chars: notes.len(),
        ..Bounds::default()
    };
    assert_eq!(
        Answer::parse("text", &answer.wire().unwrap(), &bounds).unwrap(),
        answer
    );
}

#[test]
fn invalid_output_bounds_are_refused_before_starting_a_helper() {
    let path =
        std::env::temp_dir().join(format!("jsr-invalid-helper-bound-{}", std::process::id()));
    let mut file = std::fs::File::create(&path).unwrap();
    let command = vec![std::ffi::OsString::from(
        "jsr-nonexistent-test-helper-command",
    )];
    let error = jsr_engine::helper::run(
        &mut file,
        "text",
        &command,
        &Bounds {
            chars: usize::MAX,
            ..Bounds::default()
        },
    )
    .unwrap_err();
    std::fs::remove_file(path).unwrap();
    assert_eq!(error.kind, jsr_engine::Kind::Usage);
    assert!(error.message.contains("helper output bound overflow"));
}

#[test]
fn a_fresh_readable_empty_root_is_seen_and_complete() {
    let d = Arc::new(MemoryDisk::new());
    let mut engine = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut engine,
        Data {
            files: vec![],
            incomplete: false,
        },
    );
    let empty = index(&engine, &d);
    assert!(empty.folders[0].seen);
    assert!(empty.folders[0].complete);
    assert!(empty.coverage().contains("\"folders_not_seen\":0"));
}

#[test]
fn valid_summary_counts_are_bounded_by_their_encoding_not_an_arbitrary_reason_count() {
    let mut summary = jsr_engine::Summary {
        places: 5000,
        ..jsr_engine::Summary::default()
    };
    for n in 0..5000 {
        summary.outcomes.insert(format!("failed reason-{n}"), 1);
    }
    let decoded = jsr_engine::Summary::decode(&summary.encode()).unwrap();
    assert_eq!(decoded.outcomes, summary.outcomes);
    let mut invalid = jsr_engine::Summary::default().encode();
    invalid[48..56].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(jsr_engine::Summary::decode(&invalid).is_err());
}

#[test]
fn generated_source_metadata_matches_its_bytes() {
    let source = jsr_engine::GeneratedSource {
        files: 3,
        changed: 1,
    };
    let folder = Folder {
        id: 1,
        path: b"root".to_vec(),
        seen: true,
        complete: true,
    };
    for event in source.events(&folder, &Options::default()).unwrap() {
        if let SourceEvent::File(file) = event.unwrap() {
            let jsr_engine::Input::Generated(bytes) = source.open(&folder, &file.path).unwrap()
            else {
                panic!("expected generated bytes")
            };
            assert_eq!(file.size, bytes.len() as u64);
        }
    }
}

fn engine(options: Options) -> (Engine, Arc<MemoryDisk>) {
    let d = Arc::new(MemoryDisk::new());
    let e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..options
        },
    )
    .unwrap();
    (e, d)
}
fn files(list: &[(&'static str, &'static str, i128)]) -> Data {
    Data {
        files: list.to_vec(),
        incomplete: false,
    }
}

#[test]
fn coverage_names_folders_whose_walk_was_incomplete() {
    let (mut e, d) = engine(Options::default());
    run(
        &mut e,
        files(&[("a/kept.txt", "alpha", 1), ("z.txt", "beta", 1)]),
    );
    let complete = index(&e, &d).coverage();
    assert!(complete.contains("\"folders_incomplete\":0"), "{complete}");
    run(
        &mut e,
        Data {
            files: vec![("z.txt", "beta", 1)],
            incomplete: true,
        },
    );
    let ix = index(&e, &d);
    assert!(ix.folders[0].seen && !ix.folders[0].complete);
    let incomplete = ix.coverage();
    assert!(
        incomplete.contains("\"folders_incomplete\":1"),
        "{incomplete}"
    );
    assert!(
        incomplete.contains("\"folders_not_seen\":0"),
        "{incomplete}"
    );
    assert!(ix.metadata().contains("\"folders_incomplete\":1"));
    // A folder that is not seen counts there, and not as incomplete as well.
    run(&mut e, files(&[]));
    let unseen = index(&e, &d).coverage();
    assert!(unseen.contains("\"folders_incomplete\":0"), "{unseen}");
    assert!(unseen.contains("\"folders_not_seen\":1"), "{unseen}");
}

#[test]
fn a_run_that_finds_nothing_changed_commits_nothing() {
    for small in [false, true] {
        let (mut e, d) = engine(Options {
            small,
            ..Options::default()
        });
        let data = || {
            files(&[
                ("a.txt", "alpha", 1),
                ("b.txt", "beta", 1),
                ("c.xyz", "other", 1),
            ])
        };
        let mut first = Vec::new();
        e.run(&[PathBuf::from("root")], &data(), &mut first)
            .unwrap();
        assert!(String::from_utf8(first).unwrap().contains("committed"));
        // After a run the table's upkeep has been done: no step of the table is due.
        let commit = e.writer.commit_number();
        let work = e.writer.upkeep().unwrap();
        assert_eq!((work.merged_runs, work.more), (0, false));
        let commit = commit.max(e.writer.commit_number());
        let files_before = d.list().unwrap().len();
        for _ in 0..3 {
            let mut out = Vec::new();
            let report = e.run(&[PathBuf::from("root")], &data(), &mut out).unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap(),
                "",
                "a run with nothing to do printed"
            );
            assert_eq!(e.writer.commit_number(), commit);
            assert_eq!((e.readers_run, e.fingerprinted), (0, 0));
            assert!(report.contains(&format!("\"commit\":{commit}")), "{report}");
        }
        assert_eq!(d.list().unwrap().len(), files_before);
        assert_eq!(index(&e, &d).search("alpha", 10).unwrap().len(), 1);
    }
}

#[test]
fn small_commits_gather_in_level_0_of_the_table() {
    // Ten commits of one file each: the store's own trigger would merge every fourth into
    // level 1; the engine lets level 0 hold more, and every answer is there all the same.
    let (mut e, d) = engine(Options {
        commit_every: 1,
        ..Options::default()
    });
    let listed: Vec<(&'static str, &'static str, i128)> = (0..10)
        .map(|i| {
            let name: &'static str = format!("f{i}.txt").leak();
            let text: &'static str = format!("word{i} shared").leak();
            (name, text, 1)
        })
        .collect();
    let mut out = Vec::new();
    e.run(&[PathBuf::from("root")], &files(&listed), &mut out)
        .unwrap();
    let level0 = e
        .writer
        .reader()
        .levels()
        .unwrap()
        .iter()
        .filter(|file| file.0 == 0)
        .count();
    assert!(
        (10..jsr_engine::TABLE_LEVEL0_FILES).contains(&level0),
        "level 0 holds {level0} files after ten commits"
    );
    assert_eq!(index(&e, &d).search("shared", 20).unwrap().len(), 10);
}

#[test]
fn after_a_merge_of_word_pieces_no_step_of_the_table_is_due() {
    // Seven pieces of three documents; the bound keeps them from being merged.
    let (mut e, _d) = engine(Options {
        small: true,
        commit_every: 3,
        piece_merge_bytes: 600,
        ..Options::default()
    });
    let listed = |changed: usize| -> Vec<(&'static str, &'static str, i128)> {
        (0..21)
            .map(|i| {
                let name: &'static str = format!("f{i:02}.txt").leak();
                // Two of the three documents of the first `changed` pieces are other ones.
                let new = i / 3 < changed && i % 3 < 2;
                let text: &'static str = format!("word{i} shared{}", u8::from(new)).leak();
                (name, text, if new { 2 } else { 1 })
            })
            .collect()
    };
    let mut out = Vec::new();
    e.run(&[PathBuf::from("root")], &files(&listed(0)), &mut out)
        .unwrap();
    assert_eq!(e.writer.reader().pieces().unwrap().len(), 7);
    // One commit marks two thirds of four pieces: each is written again alone, and each
    // of these merges takes its marks out of the table in a commit of its own.
    e.options.commit_every = 100;
    let before = e.writer.commit_number();
    e.run(&[PathBuf::from("root")], &files(&listed(4)), &mut out)
        .unwrap();
    assert!(
        e.writer.commit_number() >= before + 5,
        "one commit of documents and four merges"
    );
    let work = e.writer.upkeep().unwrap();
    assert_eq!(
        (work.merged_runs, work.more),
        (0, false),
        "a step of the table was still due after the run"
    );
}

#[test]
fn marks_leave_with_their_piece() {
    let (mut e, d) = engine(Options {
        small: true,
        commit_every: 3,
        walk_batch: 7,
        ..Options::default()
    });
    let texts = ["alpha one", "beta two", "gamma three"];
    for round in 0..30i128 {
        let list: Vec<_> = (0..10usize)
            .map(|n| {
                let name: &'static str = Box::leak(format!("f{n:02}.txt").into_boxed_str());
                // Every round changes every third file, another third each time.
                let version = (round as usize + 2 - n % 3) / 3;
                (name, texts[(version + n) % 3], 1 + version as i128)
            })
            .collect();
        run(&mut e, files(&list));
        // The index's own check: rows of marks only for held pieces, counted rightly.
        let ix = index(&e, &d);
        ix.check().unwrap();
        let rows = ix
            .reader
            .range(Some(b"d"), Some(b"e"), 10_000)
            .unwrap()
            .len();
        let pieces = ix.reader.pieces().unwrap().len();
        assert!(
            rows <= pieces,
            "{rows} rows of marks for {pieces} pieces in round {round}"
        );
        assert_eq!(ix.summary.documents, 10);
    }
    let ix = index(&e, &d);
    assert_eq!(
        ix.search("alpha", 20).unwrap().len()
            + ix.search("beta", 20).unwrap().len()
            + ix.search("gamma", 20).unwrap().len(),
        10
    );
}

#[test]
fn a_bound_on_merging_changes_no_answer() {
    let source = jsr_engine::GeneratedSource {
        files: 60,
        changed: 0,
    };
    let build = |piece_merge_bytes| {
        let (mut e, d) = engine(Options {
            small: true,
            commit_every: 3,
            walk_batch: 7,
            piece_merge_bytes,
            ..Options::default()
        });
        e.run(&[PathBuf::from("root")], &source, &mut std::io::sink())
            .unwrap();
        // Ten files change: their old documents are marked in the pieces that hold them.
        let changed = jsr_engine::GeneratedSource {
            files: 60,
            changed: 10,
        };
        e.run(&[PathBuf::from("root")], &changed, &mut std::io::sink())
            .unwrap();
        (e, d)
    };
    let (merged, md) = build(Options::default().piece_merge_bytes);
    let (apart, ad) = build(1);
    let (one, many) = (index(&merged, &md), index(&apart, &ad));
    one.check().unwrap();
    many.check().unwrap();
    assert!(one.reader.pieces().unwrap().len() <= 2);
    // With a bound no two pieces fit under, nothing is merged: one piece for every commit
    // that brought documents, less the pieces written again alone or emptied.
    assert!(
        many.reader.pieces().unwrap().len() > 10,
        "{:?}",
        many.reader.pieces().unwrap()
    );
    for query in [
        "alpha",
        "changed",
        "generated",
        "\"generated 00000001\"",
        "00000059",
    ] {
        let answer = |i: &Index| {
            i.search(query, 100)
                .unwrap()
                .into_iter()
                .map(|h| (h.path, h.score))
                .collect::<Vec<_>>()
        };
        assert_eq!(answer(&one), answer(&many), "{query}");
    }
    let dump = |i: &Index| {
        let mut out = Vec::new();
        i.dump(&mut out).unwrap();
        out
    };
    assert_eq!(dump(&one), dump(&many));
}

#[test]
fn the_dump_names_every_part_of_a_record() {
    let (mut e, d) = engine(Options::default());
    run(&mut e, files(&[("a.txt", "alpha", 1)]));
    let mut out = Vec::new();
    index(&e, &d).dump(&mut out).unwrap();
    let dump = String::from_utf8(out).unwrap();
    // The outcome "full" and the text "alpha", the latter with its SHA-256.
    assert!(
        dump.contains("\"parts\":[{\"name\":\"outcome\",\"bytes\":4,\"sha256\":\""),
        "{dump}"
    );
    assert!(
        dump.contains("{\"name\":\"text\",\"bytes\":5,\"sha256\":\"8ed3f6ad685b959ead7022518e1af76cd816f8e8ec7ccdda1ed4018e8f2223f8\"}"),
        "{dump}"
    );
}

#[test]
fn a_cut_or_over_record_serves_while_no_bound_is_larger() {
    let old = Bounds::default();
    for outcome in ["cut chars", "over file-bytes", "over memory-bytes"] {
        assert!(decide::serves("text", outcome, &old.key(), &old));
        let lower = Bounds {
            chars: old.chars - 1,
            file_bytes: old.file_bytes - 1,
            memory_bytes: old.memory_bytes - 1,
            ..old.clone()
        };
        assert!(
            decide::serves("text", outcome, &old.key(), &lower),
            "{outcome}: all bounds lowered"
        );
        // Each bound raised alone, while the others are lowered, makes the file read again.
        for raised in [
            Bounds {
                chars: old.chars + 1,
                ..lower.clone()
            },
            Bounds {
                file_bytes: old.file_bytes + 1,
                ..lower.clone()
            },
            Bounds {
                memory_bytes: old.memory_bytes + 1,
                ..lower.clone()
            },
        ] {
            assert!(
                !decide::serves("text", outcome, &old.key(), &raised),
                "{outcome} under {raised:?}"
            );
        }
    }
    assert!(!decide::serves(
        "text",
        "cut pages",
        "chars=1;file-bytes=1;memory-bytes=1;pages=1",
        &old
    ));
    assert!(decide::serves("text", "failed binary content", "", &old));
    assert!(decide::serves("text", "no-text", "chars=1", &old));
}

#[test]
fn reader_bound_results_serve_under_changed_program_bounds() {
    let old = Bounds::default();
    let larger = Bounds {
        chars: old.chars + 1,
        file_bytes: old.file_bytes + 1,
        memory_bytes: old.memory_bytes + 1,
        ..old.clone()
    };
    for (reader, outcome, bound) in [
        ("pdf", "cut pdf-form-nesting", "pdf-form-nesting=16"),
        ("docx", "over docx-entries", "docx-entries=20000"),
        ("xlsx", "cut xlsx-ratio", "xlsx-ratio=100"),
        ("pptx", "over pptx-entries", "pptx-entries=20000"),
    ] {
        assert!(decide::serves(
            reader,
            outcome,
            &format!("{};{bound}", old.key()),
            &larger
        ));
    }
    assert!(!decide::serves(
        "text",
        "cut chars",
        &old.key(),
        &Bounds {
            chars: old.chars + 1,
            file_bytes: old.file_bytes - 1,
            ..old.clone()
        }
    ));
}

#[test]
fn a_whole_pasted_phrase_preserves_the_physical_matches_of_a_typed_phrase() {
    let d = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(
        d.clone(),
        Options {
            now: Some(10_000_000_000),
            ..Options::default()
        },
    )
    .unwrap();
    run(
        &mut e,
        Data {
            files: vec![
                ("right.txt", "ash pulley", 1),
                ("other.txt", "pulley made of ash", 1),
                ("partial.txt", "ash", 1),
            ],
            incomplete: false,
        },
    );
    let ix = index(&e, &d);
    let paths = |q| {
        ix.search(q, 10)
            .unwrap()
            .into_iter()
            .map(|h| h.path)
            .collect::<Vec<_>>()
    };
    for q in [
        "\"ash pulley\"",
        "“ash pulley”",
        "„ash pulley“",
        "«\u{202f}ash pulley\u{202f}»",
    ] {
        assert_eq!(paths(q), ["right.txt"], "{q}");
    }
    let loose = paths("ash pulley");
    assert_eq!(loose.len(), 3);
    for q in ["“ash pulley", "„ash pulley”", "»ash pulley«"] {
        assert_eq!(paths(q), loose, "{q}");
    }
}

#[test]
fn a_recent_complete_mailbox_has_saved_source_context_before_its_recency_recheck() {
    let now = 10_000_000_000;
    let disk = Arc::new(MemoryDisk::new());
    let mut engine = Engine::on_disk(
        disk.clone(),
        Options {
            now: Some(now),
            reader_makers: [("mbox".to_owned(), jsr_extract::Kind::Mbox.maker())]
                .into_iter()
                .collect(),
            ..Options::default()
        },
    )
    .unwrap();
    let data = || Data {
        files: vec![(
            "shelf.mbox",
            "From a@example.invalid Sun Dec 20 09:00:00 2026\nSubject: Workshop\n\nCopper pulley\n",
            now,
        )],
        incomplete: false,
    };
    run(&mut engine, data());
    for recent in [true, false] {
        let ix = index(&engine, &disk);
        let folder = &ix.folders[0];
        let (_, place) = ix.ranked_place(&folder.path, b"shelf.mbox").unwrap();
        assert_eq!(place.again, recent, "pending normal recency recheck");
        let (_, reading) = ix
            .text_for_reading(folder, b"shelf.mbox", None)
            .unwrap()
            .unwrap();
        let ((text, _), context) = reading.expect("ordinary full saved reading");
        assert!(String::from_utf8(text).unwrap().contains("Copper pulley"));
        assert!(
            context.read_as_mailbox,
            "fresh and subsequently reconfirmed readings are both from the mailbox reader"
        );
        engine.options.now = Some(now + 10_000_000_000);
        run(&mut engine, data());
    }
}

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

#[test]
fn a_reading_the_store_cannot_hold_is_that_file_s_outcome_and_the_run_goes_on() {
    let mut options = Options::default();
    options.bounds.chars = 100_000_000;
    let most = options.store().max_item_bytes;
    let (mut e, d) = engine(options);
    let large = leaked("a".repeat(most));
    let set = || {
        files(&[
            ("a.txt", "early", 1),
            ("large.txt", large, 1),
            ("z.txt", "late", 1),
        ])
    };
    run(&mut e, set());
    let mut out = Vec::new();
    index(&e, &d).dump(&mut out).unwrap();
    let dump = String::from_utf8(out).unwrap();
    assert_eq!(dump.lines().count(), 3, "every file is served");
    assert!(
        dump.contains("\"status\":\"over memory-bytes\""),
        "{}",
        &dump[..dump.len().min(2000)]
    );
    // Settled: the next run reads nothing again.
    let commit = index(&e, &d).reader.commit_number();
    run(&mut e, set());
    assert_eq!(index(&e, &d).reader.commit_number(), commit);
}

#[test]
fn a_text_with_more_words_than_a_piece_holds_is_read_in_part_and_the_run_goes_on() {
    let (mut e, d) = engine(Options::default());
    // One character stands for four words here, so this text is within every other bound.
    let long = leaked("\u{337f}".repeat(2_500_001));
    let set = |m| {
        files(&[
            ("a.txt", "early", 1),
            ("long.txt", long, m),
            ("z.txt", "late", 1),
        ])
    };
    run(&mut e, set(1));
    let ix = index(&e, &d);
    assert_eq!(ix.summary.outcomes.get("cut chars"), Some(&1));
    assert_eq!(ix.summary.outcomes.get("full"), Some(&2));
    let commit = ix.reader.commit_number();
    run(&mut e, set(1));
    assert_eq!(index(&e, &d).reader.commit_number(), commit, "settled");
    // Touched only: the same words, still said to be a part.
    run(&mut e, set(2));
    let ix = index(&e, &d);
    assert_eq!(ix.summary.outcomes.get("cut chars"), Some(&1));
    ix.check().unwrap();
}
