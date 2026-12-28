#![allow(clippy::unwrap_used, clippy::panic, reason = "test assertions")]

mod support;
use jsr_meaning::*;
use jsr_record::{Key, Part, Record, Vectors, checksum, encode};
use std::collections::BTreeSet;
use support::*;

fn keep_test_codes(memory: &mut Memory) {
    let (mut worker, _) = session([]);
    run(memory, Some(&mut worker)).unwrap();
}

fn set_estimate(row: &mut [u8], passage: usize, scalar: f64) {
    let first = 32 + passage * code::CODE_BYTES;
    let code = &mut row[first..first + code::CODE_BYTES];
    // A zero factor leaves the supplied scalar plus the question bias.
    code.fill(0);
    code[48..56].copy_from_slice(&scalar.to_le_bytes());
}

#[test]
fn code_search_cuts_globally_by_native_paths_and_filters_first() {
    let mut memory = Memory::default();
    for i in 0..999 {
        let name = format!("a{i:04}");
        memory.add(name.as_bytes(), b"fill", Some("middle"));
    }
    memory.add_at(b"old", b"/mail-old", b"z", b"top", Some("best"));
    memory.add_at(b"preferred", b"/mail", b"z", b"top", Some("best"));
    keep_test_codes(&mut memory);
    for (place, codes) in &mut memory.kept.codes {
        let scalar = if place.starts_with(b"a") { 2.0 } else { 1.0 };
        set_estimate(&mut codes[0], 0, scalar);
    }
    let question = unit(0, 1.0);
    let (hits, counts) = search_code(&memory, &question, MAKER, None, 1).unwrap();
    assert_eq!(counts.groups_scored, 1000);
    assert_eq!(hits[0].place, b"preferred");
    let allowed = BTreeSet::from([b"old".to_vec()]);
    let (hits, counts) = search_code(&memory, &question, MAKER, Some(&allowed), 1).unwrap();
    assert_eq!(counts.rows, 1);
    assert_eq!(hits[0].place, b"old");
}

#[test]
fn code_search_scores_all_passages_exactly() {
    let mut memory = Memory::default();
    let text = text_for(&["middle".into(), "best".into()]);
    memory.add(b"a", b"a", Some(&text));
    keep_test_codes(&mut memory);
    let row = &mut memory.kept.codes.get_mut(b"a".as_slice()).unwrap()[0];
    set_estimate(row, 0, 9.0);
    set_estimate(row, 1, 1.0);
    let question = unit(0, 1.0);
    let (hits, counts) = search_code(&memory, &question, MAKER, None, 1).unwrap();
    assert_eq!(counts.groups_scored, 1);
    assert_eq!(hits, search(&memory, &question, MAKER, None, 1).unwrap());
    assert_eq!(hits[0].score, 1.0);
}

#[test]
fn code_search_limits_groups_of_one_place() {
    let mut memory = Memory::default();
    let mut labels = vec!["middle".to_owned(); 8 * GROUP_SIZE];
    labels.push("best".into());
    let text = text_for(&labels);
    memory.add(b"a", b"a", Some(&text));
    memory.add(b"b", b"b", Some("best"));
    keep_test_codes(&mut memory);
    let codes = memory.kept.codes.get_mut(b"a".as_slice()).unwrap();
    assert_eq!(codes.len(), 9);
    for row in codes.iter_mut().take(8) {
        for passage in 0..GROUP_SIZE {
            set_estimate(row, passage, 2.0);
        }
    }
    set_estimate(&mut codes[8], 0, 0.0);
    let (hits, counts) = search_code(&memory, &unit(0, 1.0), MAKER, None, 1).unwrap();
    assert_eq!(counts.groups_scored, 9);
    assert_eq!(hits[0].place, b"b");
}

#[test]
fn code_search_checks_the_summary_and_selected_records() {
    let mut memory = Memory::default();
    let version = memory.add(b"a", b"a", Some("best"));
    keep_test_codes(&mut memory);
    let question = unit(0, 1.0);
    let codes = memory.kept.codes.remove(b"a".as_slice()).unwrap();
    assert!(matches!(
        search_code(&memory, &question, MAKER, None, 1),
        Err(Error::Damage(_))
    ));
    memory.kept.codes.insert(b"a".to_vec(), codes);
    let state = &memory.kept.states[b"a".as_slice()];
    let key = group_key(version.fingerprint, state.groups[0]).unwrap();
    memory.kept.records.remove(&key);
    assert!(matches!(
        search_code(&memory, &question, MAKER, None, 1),
        Err(Error::Damage(_))
    ));
}

#[test]
fn cut_uses_python_whitespace_word_and_byte_bounds() {
    let passages: Vec<_> = cut("  a\u{1c}\u{1f}א\t中\u{85}b  ").collect();
    assert_eq!(passages.len(), 1);
    assert_eq!(passages[0].text, "a א 中 b");
    assert_eq!(passages[0].range, 2..14);
    assert_eq!(passages[0].hash, checksum("a א 中 b".as_bytes()));
    assert!(cut("\u{1d}\u{2009}\r\n").next().is_none());
    let raw = format!("{}é tail", "X".repeat(4095));
    let long: Vec<_> = cut(&raw).collect();
    assert_eq!(long[0].range, 0..4095);
    assert_eq!(long[1].range, 4095..4102);
    assert_eq!(long[1].text, "é tail");
    let words = "a ".repeat(201);
    assert_eq!(
        cut(&words).map(|p| p.range).collect::<Vec<_>>(),
        [0..399, 400..401]
    );
}

#[test]
fn groups_follow_content_and_sources_across_portions() {
    assert_eq!(
        MAKER,
        format!(
            "bekko-a8m;model={MODEL_SHA256};tokenizer={TOKENIZER_SHA256};embed=1;setting-normalise=31;setting-pooling=6d65616e;setting-prefix=;setting-tokens=353132"
        )
    );
    let text = text_for(&distinct(65));
    let make = |budget| {
        let mut memory = Memory::default();
        memory.byte_budget = budget;
        let version = memory.add(b"a", b"content", Some(&text));
        let (mut worker, _) = session([]);
        run(&mut memory, Some(&mut worker)).unwrap();
        (version, memory.kept)
    };
    let (version, normal) = make(8 * 1024 * 1024);
    let (_, small) = make(16 * 1024);
    let state = &normal.states[b"a".as_slice()];
    assert_eq!(small.states[b"a".as_slice()], *state);
    assert_eq!(state.groups.len(), 2);
    let ordered_sources: Vec<_> = text.lines().map(|line| checksum(line.as_bytes())).collect();
    for (hashes, given) in ordered_sources.chunks(64).zip(&state.groups) {
        assert_eq!(*given, checksum(hashes.as_flattened()));
        let key = group_key(version.fingerprint, *given).unwrap();
        assert_ne!(key, group_key(checksum(b"other content"), *given).unwrap());
        let bytes = &normal.records[&key];
        let record = Record::read(bytes, bytes.len(), Some(&key)).unwrap();
        assert_eq!(
            (record.kind, record.form, record.bounds),
            ("vectors", 1, b"".as_slice())
        );
        assert_eq!(record.maker, MAKER.as_bytes());
        assert_eq!(read_vectors(bytes, &key).unwrap().sources, hashes);
    }
}

#[test]
fn stage_orders_batches_reuses_copies_and_preserves_duplicates_and_bits() {
    let mut labels = distinct(63);
    labels[0] = "best-long".into();
    labels.push(labels[0].clone());
    let mut twice = labels.clone();
    twice.extend(labels.clone());
    let text = text_for(&twice);
    let mut memory = Memory::default();
    let version = memory.add(b"a\xff", b"content", Some(&text));
    memory.add(b"a\xfe", b"content", Some(&text));
    memory.add(b"blank", b"blank", Some("\u{1e}"));
    memory.add(b"binary", b"binary", None);
    let (mut model, journal) = session([]);
    let report = run(&mut memory, Some(&mut model)).unwrap();
    assert_eq!(
        (report.groups_made, report.groups_found, report.requests),
        (1, 3, 5)
    );
    assert_eq!(
        (
            report.coverage.served,
            report.coverage.passages,
            report.coverage.over_limit_passages
        ),
        (4, 256, 8)
    );
    assert_eq!(
        (
            report.coverage.waiting(),
            report.runner_starts,
            memory.vector_count()
        ),
        (0, 1, 1)
    );
    let state = &memory.kept.states[b"a\xff".as_slice()];
    assert_eq!(
        (state.passages, state.over_limit, state.groups.len()),
        (128, 4, 2)
    );
    assert_eq!(state.groups[0], state.groups[1]);
    assert_eq!(memory.kept.states[b"blank".as_slice()].passages, 0);
    assert_eq!(memory.kept.states[b"binary".as_slice()].passages, 0);

    let mut expected: Vec<_> = text.lines().take(63).map(str::to_owned).collect();
    expected.sort_by_key(|line| (line.len(), checksum(line.as_bytes())));
    let log = journal.borrow();
    for (i, requested) in expected.chunks(16).enumerate() {
        assert_eq!(&log.requests[i].2, requested);
    }
    assert!(log.requests[4].2.is_empty());
    assert_eq!(log.ended, [(1, false)]);

    let mut count = 0;
    inspect(&memory, &version, state, |passage, tokens, vector| {
        let want = scripted_vector(&passage.text);
        assert_eq!(tokens, want.tokens);
        assert!(
            vector
                .iter()
                .zip(want.numbers)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        count += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(count, 128);
    let key = group_key(version.fingerprint, state.groups[0]).unwrap();
    let record = read_vectors(&memory.kept.records[&key], &key).unwrap();
    assert_eq!(
        record.notes,
        Some("onnxruntime 1.31.1; threads=4; device=cpu")
    );
}

#[test]
fn portions_resume_after_record_only_commits_and_publish_state_with_last() {
    let mut memory = Memory::default();
    memory.byte_budget = 32 * 1024;
    let text = text_for(&distinct(193));
    let version = memory.add(b"a", b"content", Some(&text));
    memory.fail_commit = Some(3);
    let (mut worker, journal) = session([]);
    assert_eq!(
        run(&mut memory, Some(&mut worker)),
        Err(Error::Ledger("publication failed"))
    );
    assert_eq!(memory.snapshots.len(), 2);
    assert_eq!(memory.vector_count(), 2);
    assert!(memory.snapshots.iter().all(|c| c.states.is_empty()));
    assert_eq!(journal.borrow().ended, [(1, false)]);

    memory.reopen();
    memory.fail_commit = None;
    let (mut worker, journal) = session([]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!((report.groups_made, report.groups_found), (2, 2));
    let remaining: usize = journal
        .borrow()
        .requests
        .iter()
        .map(|(_, _, texts)| texts.len())
        .sum();
    assert_eq!(remaining, 65);
    assert_eq!(memory.snapshots.len(), 4);
    assert!(memory.snapshots[2].states.is_empty());
    let state = &memory.kept.states[b"a".as_slice()];
    assert_eq!(state.groups.len(), 4);
    let last = &memory.snapshots[3];
    assert!(last.states.contains_key(b"a".as_slice()));
    assert!(
        last.records
            .contains_key(&group_key(version.fingerprint, state.groups[3]).unwrap())
    );
    for snapshot in &memory.snapshots {
        for state in snapshot.states.values() {
            assert!(state.groups.iter().all(|&given| {
                snapshot
                    .records
                    .contains_key(&group_key(version.fingerprint, given).unwrap())
            }));
        }
    }

    memory.reopen();
    let (mut worker, _) = session([]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(
        (
            memory.visits,
            memory.reads.get(),
            report.runner_starts,
            report.groups_found
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(memory.snapshots.len(), 4);
}

#[test]
fn states_share_final_group_boundary_with_their_records() {
    let mut memory = Memory::default();
    memory.byte_budget = 120 * 1024;
    let version = memory.add(b"a", b"content", Some(&text_for(&distinct(128))));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(memory.snapshots.len(), 1);
    let commit = &memory.snapshots[0];
    let state = &commit.states[b"a".as_slice()];
    let last_key = group_key(version.fingerprint, state.groups[1]).unwrap();
    assert!(commit.records.contains_key(&last_key));
    assert!(memory.byte_portions[0] <= memory.byte_budget + commit.records[&last_key].len() + 164);
}

#[test]
fn a_trailing_reused_group_does_not_separate_the_state_from_the_last_new_group() {
    let mut memory = Memory::default();
    memory.byte_budget = 32 * 1024;
    let mut labels = distinct(64);
    labels.extend(labels.clone());
    memory.add(b"one", b"a", Some(&text_for(&labels)));
    let (mut worker, _) = session([]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!((report.groups_made, report.groups_found), (1, 1));
    assert_eq!(memory.snapshots.len(), 1);
    assert_eq!(
        memory.snapshots[0].states[b"one".as_slice()].groups.len(),
        2
    );
}

#[test]
fn row_only_portions_obey_both_counts_and_charged_bytes() {
    let mut memory = Memory::default();
    memory.row_budget = MAX_ROWS + 10;
    for n in 0..(MAX_ROWS + 1) {
        memory.add(&n.to_be_bytes(), b"same", None);
    }
    let report = run::<_, Script>(&mut memory, None).unwrap();
    assert_eq!(
        (report.coverage.served, report.runner_starts),
        ((MAX_ROWS + 1) as u64, 0)
    );
    assert_eq!(
        memory
            .snapshots
            .iter()
            .map(|commit| commit.states.len())
            .collect::<Vec<_>>(),
        [MAX_ROWS, MAX_ROWS + 1]
    );

    let mut small = Memory::default();
    small.byte_budget = 250;
    for n in 0..7u8 {
        small.add(&[n], b"same", None);
    }
    run::<_, Script>(&mut small, None).unwrap();
    assert_eq!(small.byte_portions, [300, 300, 100]);
}

#[test]
fn an_oversized_row_leaves_confirmed_records_and_a_retry_reason() {
    let mut memory = Memory::default();
    memory.add(b"a", b"content", Some("best"));
    memory.row_fits = false;
    let (mut worker, _) = session([]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(report.coverage.waiting(), 1);
    assert_eq!(memory.vector_count(), 1);
    let why = "meaning state exceeds the store item bound";
    assert_eq!(memory.kept.tries[b"a".as_slice()].reason, why);
    assert_eq!(report.waiting_reasons[why], 1);
    memory.reopen();
    memory.row_fits = true;
    let report = run::<_, Script>(&mut memory, None).unwrap();
    assert_eq!(
        (
            report.groups_found,
            report.runner_starts,
            report.coverage.waiting()
        ),
        (1, 0, 0)
    );
    assert!(memory.kept.tries.is_empty());
}

#[test]
fn carry_only_serves_complete_groups_and_found_damage_is_fatal() {
    let text = text_for(&distinct(65));
    let mut source = Memory::default();
    let version = source.add(b"a", b"content", Some(&text));
    let (mut worker, _) = session([]);
    run(&mut source, Some(&mut worker)).unwrap();
    let [first, last] = source.kept.states[b"a".as_slice()].groups.as_slice() else {
        panic!("expected two groups");
    };
    let first_key = group_key(version.fingerprint, *first).unwrap();
    let last_key = group_key(version.fingerprint, *last).unwrap();
    let mut dest = Memory::default();
    dest.add(b"a", b"content", Some(&text));
    dest.add(b"empty", b"no text", None);
    dest.insert_record(source.kept.records[&first_key].clone());
    let report = run::<_, Script>(&mut dest, None).unwrap();
    assert_eq!(
        (
            report.groups_found,
            report.coverage.served,
            report.coverage.waiting()
        ),
        (1, 1, 1)
    );
    assert!(!dest.kept.states.contains_key(b"a".as_slice()));

    dest.reopen();
    dest.kept
        .records
        .insert(last_key.clone(), source.kept.records[&first_key].clone());
    assert!(matches!(
        run::<_, Script>(&mut dest, None),
        Err(Error::Damage(_))
    ));

    dest.reopen();
    dest.insert_record(source.kept.records[&last_key].clone());
    let report = run::<_, Script>(&mut dest, None).unwrap();
    assert_eq!(
        (
            report.coverage.served,
            report.groups_found,
            report.runner_starts
        ),
        (2, 2, 0)
    );
    assert_eq!(
        dest.kept.records[&first_key],
        source.kept.records[&first_key]
    );
}

#[test]
fn failed_group_retries_from_first_batch_and_then_next_run_can_recover() {
    let mut memory = Memory::default();
    let text = text_for(&distinct(21));
    memory.add(b"a", b"a", Some(&text));
    memory.add(b"b", b"b", Some("best"));
    let wrong = || Plan {
        faults: [(2, Fault::Response("number"))].into(),
        ..Plan::default()
    };
    let (mut worker, journal) = session([wrong(), wrong()]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(
        (report.groups_made, report.runner_starts, report.requests),
        (1, 3, 6)
    );
    assert_eq!(
        memory.kept.tries[b"a".as_slice()].reason,
        "model answered wrongly"
    );
    assert!(!memory.kept.states.contains_key(b"a".as_slice()));
    assert!(memory.kept.states.contains_key(b"b".as_slice()));
    {
        let journal = journal.borrow();
        assert_eq!(journal.requests[0].2, journal.requests[2].2);
        assert_eq!(journal.requests[1].2, journal.requests[3].2);
        assert_eq!(journal.ended, [(1, true), (2, true), (3, false)]);
    }
    memory.reopen();
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(
        (
            report.coverage.served,
            report.groups_made,
            report.groups_found,
            report.runner_starts,
            report.requests
        ),
        (2, 1, 0, 1, 3)
    );
    assert!(memory.kept.tries.is_empty());
}

#[test]
fn startup_checks_both_hashes_maker_threads_and_frame() {
    let mut trailing = ready(MAKER, LIBRARY, LIBRARY, 4);
    trailing.push(1);
    for (frame, expect) in [
        (
            ready(MAKER, [0; 32], LIBRARY, 4),
            StartupError::RuntimeNotAdmitted,
        ),
        (
            ready(MAKER, LIBRARY, [0; 32], 4),
            StartupError::RuntimeNotAdmitted,
        ),
        (
            ready(MAKER, [0; 32], [0; 32], 4),
            StartupError::RuntimeNotAdmitted,
        ),
        (
            ready("other", LIBRARY, LIBRARY, 4),
            StartupError::NotStarted("invalid ready frame".into()),
        ),
        (
            ready(MAKER, LIBRARY, LIBRARY, 6),
            StartupError::NotStarted("invalid ready frame".into()),
        ),
        (
            trailing,
            StartupError::NotStarted("invalid ready frame".into()),
        ),
        (
            b"\x01cannot load".to_vec(),
            StartupError::RuntimeNotLoadable("cannot load".into()),
        ),
    ] {
        let (mut worker, journal) = session([Plan {
            ready: Some(frame),
            ..Plan::default()
        }]);
        assert_eq!(worker.question("best"), Err(QuestionError::Startup(expect)));
        assert!(journal.borrow().requests.is_empty());
        assert_eq!(journal.borrow().ended, [(1, true)]);
    }
}

#[test]
fn startup_failures_report_the_processes_actually_started() {
    for started in [false, true] {
        let mut memory = Memory::default();
        memory.add(b"one", b"a", Some("one"));
        let (mut worker, journal) = session([Plan {
            launch_error: Some(LaunchError {
                started,
                reason: "fixture launch failed".into(),
                closing: Closing::Clean,
            }),
            ..Plan::default()
        }]);
        let report = run(&mut memory, Some(&mut worker)).unwrap();
        assert_eq!(
            report.stage,
            StageStatus::Unavailable("runner not started: fixture launch failed".into())
        );
        assert_eq!(report.runner_starts, u64::from(started));
        assert_eq!(report.runner_starts, journal.borrow().starts);
        assert!(journal.borrow().requests.is_empty());
        assert!(memory.kept.tries.is_empty());
    }
}

#[test]
fn startup_failure_commits_reused_states_and_does_not_write_last_tries() {
    let mut memory = Memory::default();
    memory.add(b"source", b"same", Some("best"));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    memory.add(b"copy", b"same", Some("best"));
    memory.add(b"wait", b"new", Some("new"));
    memory.add(b"later", b"later", Some("later"));
    memory.reopen();
    let (mut worker, journal) = session([Plan {
        ready: Some(b"\x01fixture library failure".to_vec()),
        ..Plan::default()
    }]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    let reason = "runtime not loadable: fixture library failure";
    assert_eq!(report.stage, StageStatus::Unavailable(reason.into()));
    assert_eq!(report.waiting_reasons[reason], 2);
    assert_eq!(report.coverage.served, 2);
    assert_eq!(report.not_reached, 1);
    assert!(memory.kept.tries.is_empty());
    assert!(journal.borrow().requests.is_empty());
}

fn check_failed_replacement(
    failure: Fault,
    replacement: Plan,
    startup: StartupError,
    starts: u64,
    reason: &str,
) {
    let mut memory = Memory::default();
    memory.add(b"tried", b"tried", Some("poison"));
    memory.add(b"later", b"later", Some("best"));
    let (mut worker, _) = session([
        Plan {
            faults: [(1, failure)].into(),
            ..Plan::default()
        },
        replacement,
    ]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(report.stage, StageStatus::Unavailable(startup.to_string()));
    assert_eq!(
        (report.runner_starts, report.requests, report.not_reached),
        (starts, 1, 1)
    );
    assert!(memory.kept.states.is_empty());
    assert_eq!(memory.vector_count(), 0);
    assert_eq!(report.coverage.failed_last_try, [(reason.into(), 1)].into());
    assert_eq!(report.waiting_reasons[&startup.to_string()], 1);
    assert_eq!(memory.kept.tries.len(), 1);
    assert_eq!(memory.kept.tries[b"tried".as_slice()].reason, reason);
}

#[test]
fn replacement_launch_failure_keeps_the_exchange_reason() {
    check_failed_replacement(
        Fault::Exchange(ExchangeErrorKind::Died),
        Plan {
            launch_error: Some(LaunchError {
                started: false,
                reason: "fixture launch failed".into(),
                closing: Closing::Clean,
            }),
            ..Plan::default()
        },
        StartupError::NotStarted("fixture launch failed".into()),
        1,
        "model died",
    );
}

#[test]
fn replacement_admission_failure_keeps_the_exchange_reason() {
    check_failed_replacement(
        Fault::Response("number"),
        Plan {
            ready: Some(ready(MAKER, [0; 32], [0; 32], 4)),
            ..Plan::default()
        },
        StartupError::RuntimeNotAdmitted,
        2,
        "model answered wrongly",
    );
}

#[test]
fn second_group_failure_keeps_the_second_exchange_reason() {
    let mut memory = Memory::default();
    memory.add(b"tried", b"tried", Some("poison"));
    memory.add(b"later", b"later", Some("best"));
    let (mut worker, _) = session([
        Plan {
            faults: [(1, Fault::Exchange(ExchangeErrorKind::Died))].into(),
            ..Plan::default()
        },
        Plan {
            faults: [(1, Fault::Exchange(ExchangeErrorKind::Timeout))].into(),
            ..Plan::default()
        },
    ]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(
        (report.stage, report.runner_starts, report.not_reached),
        (StageStatus::Ran, 3, 0)
    );
    let reason = "model did not answer within 30 s";
    assert_eq!(report.coverage.failed_last_try, [(reason.into(), 1)].into());
    assert_eq!(memory.kept.tries.len(), 1);
    assert_eq!(memory.kept.tries[b"tried".as_slice()].reason, reason);
    assert_eq!(memory.vector_count(), 1);
    assert!(memory.kept.states.contains_key(b"later".as_slice()));
}

#[test]
fn exhausted_start_budget_keeps_the_last_exchange_reason() {
    let mut memory = Memory::default();
    for i in 0..12u8 {
        memory.add(&[i], &[i], Some("poison"));
    }
    let failures = (0..20).map(|_| Plan {
        faults: [(1, Fault::Exchange(ExchangeErrorKind::Died))].into(),
        ..Plan::default()
    });
    let (mut worker, _) = session(failures.chain([Plan {
        faults: [(1, Fault::Exchange(ExchangeErrorKind::Timeout))].into(),
        ..Plan::default()
    }]));
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(
        (report.stage, report.runner_starts, report.not_reached),
        (StageStatus::EndedEarly, 21, 1)
    );
    let reason = "model did not answer within 30 s";
    assert_eq!(
        report.coverage.failed_last_try,
        [("model died".into(), 10), (reason.into(), 1)].into()
    );
    assert_eq!(memory.kept.tries[&[10][..]].reason, reason);
    assert!(!memory.kept.tries.contains_key(&[11][..]));
    assert!(memory.kept.states.is_empty());
    assert_eq!(memory.vector_count(), 0);
}

#[test]
fn malformed_group_answers_and_confirmation_keep_no_data() {
    use ExchangeErrorKind::*;
    let faults = [
        (2, Fault::Response("number")),
        (2, Fault::Response("count")),
        (2, Fault::Response("length")),
        (2, Fault::Response("nan")),
        (2, Fault::Response("inf")),
        (2, Fault::Response("norm")),
        (2, Fault::Response("token-low")),
        (2, Fault::Response("token-high")),
        (2, Fault::Response("kind")),
        (2, Fault::Response("trailing")),
        (2, Fault::Response("refused")),
        (2, Fault::Exchange(Partial)),
        (2, Fault::Exchange(Oversize)),
        (2, Fault::Exchange(Extra)),
        (3, Fault::Response("number")),
        (3, Fault::Exchange(Died)),
        (3, Fault::Exchange(Timeout)),
    ];
    for (number, fault) in faults {
        let mut memory = Memory::default();
        memory.add(b"a", b"a", Some(&text_for(&distinct(17))));
        let wrong = || Plan {
            faults: [(number, fault)].into(),
            ..Plan::default()
        };
        let (mut worker, journal) = session([wrong(), wrong()]);
        let report = run(&mut memory, Some(&mut worker)).unwrap();
        assert_eq!(
            (
                report.groups_made,
                memory.vector_count(),
                report.coverage.waiting()
            ),
            (0, 0, 1)
        );
        assert_eq!(journal.borrow().ended, [(1, true), (2, true)]);
        let requests = &journal.borrow().requests;
        assert_eq!(requests[0].2, requests[number as usize].2);
        assert_eq!(requests.len(), 2 * number as usize);
    }
}

#[test]
fn questions_are_confirmed_and_closing_cannot_revoke_previous_answers() {
    let (mut worker, log) = session([
        Plan {
            after_confirm: true,
            ..Plan::default()
        },
        Plan {
            closing: Closing::Ended("late output at close".into()),
            ..Plan::default()
        },
    ]);
    let first = worker.question("best");
    assert_eq!(first.unwrap(), scripted_vector("best"));
    assert_eq!(
        worker.question("next"),
        Err(QuestionError::Exchange(ExchangeError::Extra))
    );
    assert_eq!(worker.question("next").unwrap(), scripted_vector("next"));
    worker.close();
    assert_eq!(worker.take_diagnostics(), ["late output at close"]);
    assert_eq!(log.borrow().ended, [(1, true), (2, false)]);
    assert_eq!(
        log.borrow()
            .requests
            .iter()
            .map(|r| (r.0, r.1, r.2.len()))
            .collect::<Vec<_>>(),
        [(1, 1, 1), (1, 2, 0), (1, 3, 1), (2, 1, 1), (2, 2, 0)]
    );
    for fault in [
        Fault::Response("count"),
        Fault::Exchange(ExchangeErrorKind::Timeout),
    ] {
        let (mut worker, log) = session([Plan {
            faults: [(2, fault)].into(),
            ..Plan::default()
        }]);
        assert!(matches!(
            worker.question("best"),
            Err(QuestionError::Exchange(_))
        ));
        assert_eq!(log.borrow().ended, [(1, true)]);
    }
}

#[test]
fn survived_runner_prevents_another_start() {
    let mut memory = Memory::default();
    memory.add(b"a", b"a", Some("best"));
    memory.add(b"b", b"b", Some("second"));
    let (mut worker, journal) = session([Plan {
        faults: [(1, Fault::Response("number"))].into(),
        closing: Closing::Survived("test-runner pid 123".into()),
        ..Plan::default()
    }]);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    assert_eq!(
        (report.stage, report.runner_starts, report.not_reached),
        (StageStatus::EndedEarly, 1, 1)
    );
    assert_eq!(report.diagnostics, ["test-runner pid 123"]);
    assert!(worker.survived());
    assert_eq!(journal.borrow().ended, [(1, true)]);
    assert!(worker.question("next").is_err());
    assert_eq!(journal.borrow().starts, 1);
}

#[test]
fn start_budget_allows_healthy_eleventh_and_stops_on_last_failure() {
    for last_fails in [false, true] {
        let mut memory = Memory::default();
        for i in 0..12u8 {
            let text = if i < 10 || (i == 10 && last_fails) {
                "poison"
            } else {
                "best"
            };
            memory.add(&[i], &[i], Some(text));
        }
        let fail = || Plan {
            fail_text: Some(|text| text == "poison"),
            ..Plan::default()
        };
        let (mut worker, journal) = session((0..23).map(|_| fail()));
        let report = run(&mut memory, Some(&mut worker)).unwrap();
        assert_eq!(report.runner_starts, 21);
        assert_eq!(journal.borrow().starts, 21);
        assert_eq!(report.not_reached, u64::from(last_fails));
        assert_eq!(memory.kept.tries.len(), if last_fails { 11 } else { 10 });
        assert_eq!(memory.kept.states.len(), if last_fails { 0 } else { 2 });
        assert!(!memory.kept.tries.contains_key(&[11][..]));
        assert_eq!(
            report.stage,
            if last_fails {
                StageStatus::EndedEarly
            } else {
                StageStatus::Ran
            }
        );
    }
}

#[test]
fn search_scores_all_passages_ties_by_native_paths_and_cites_the_earliest() {
    let mut memory = Memory::default();
    let mut labels = distinct(64);
    labels.extend(["best-late".into(), "best-again".into()]);
    let text = text_for(&labels);
    memory.add_at(b"late", b"z", b"\xff", b"large", Some(&text));
    memory.add_at(b"root-z", b"z", b"\xfe", b"s", Some("  best "));
    memory.add_at(b"root-a", b"a", b"\xfe", b"s", Some("  best "));
    memory.add(b"negative", b"n", Some("negative"));
    memory.add(b"empty", b"empty", None);
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let all = search(&memory, &unit(0, 1.0), MAKER, None, 10).unwrap();
    assert_eq!(
        all.iter()
            .map(|h| (h.place.as_slice(), h.score))
            .collect::<Vec<_>>(),
        [
            (b"root-a".as_slice(), 1.0),
            (b"root-z", 1.0),
            (b"late", 1.0),
            (b"negative", -1.0)
        ]
    );
    assert_eq!(all[2].range, cut(&text).nth(64).unwrap().range);
    assert!(all[2].over_limit);
    assert_eq!(all[0].range, 2..6);
    assert_eq!(
        search(&memory, &unit(0, 1.0), MAKER, None, 2).unwrap(),
        all[..2]
    );
    assert!(
        search(&memory, &unit(0, 1.0), MAKER, None, 0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn search_filters_allowed_sets_and_refuses_invalid_question_inputs() {
    let mut memory = Memory::default();
    memory.add(b"best-place", b"a", Some("best"));
    memory.add(b"negative", b"b", Some("negative"));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let allow = BTreeSet::from([b"negative".to_vec()]);
    let question = unit(0, 1.0);
    let hits = search(&memory, &question, MAKER, Some(&allow), 1).unwrap();
    assert_eq!(hits[0].place, b"negative");
    assert!(
        search(&memory, &question, MAKER, Some(&BTreeSet::new()), 1)
            .unwrap()
            .is_empty()
    );
    let mut nan = question;
    nan[200] = f32::NAN;
    for (vector, maker) in [
        (&question[..383], MAKER),
        (&nan[..], MAKER),
        (&unit(0, 2.0)[..], MAKER),
        (&question[..], "other-maker"),
    ] {
        assert!(matches!(
            search(&memory, vector, maker, Some(&BTreeSet::new()), 1),
            Err(Error::InvalidQuestion(_))
        ));
    }
}

#[test]
fn inspect_and_hit_detect_mismatched_served_sources_and_parked_state_is_ignored() {
    let mut memory = Memory::default();
    let wrong = memory.add(b"one", b"a", Some("best file"));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let state = memory.kept.states[b"one".as_slice()].clone();
    let version = memory.add(b"one", b"a", Some("new now"));
    assert_eq!(version, wrong);
    memory.kept.states.insert(b"one".to_vec(), state.clone());
    assert!(matches!(
        inspect(&memory, &version, &state, |_, _, _| Ok(())),
        Err(Error::Damage(_))
    ));
    assert!(matches!(
        search(&memory, &unit(0, 1.0), MAKER, None, 1),
        Err(Error::Damage(_))
    ));
    memory.add(b"one", b"a", Some("best file"));
    memory.kept.states.insert(
        b"one".to_vec(),
        State {
            cut: cut_version() + 1,
            ..state
        },
    );
    assert!(
        search(&memory, &unit(0, 1.0), MAKER, None, 1)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn served_text_view_refuses_vectors_with_a_text_shaped_part() {
    let mut memory = Memory::default();
    let initial = memory.add(b"one", b"a", Some("best"));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let state = memory.kept.states[b"one".as_slice()].clone();
    let key = group_key(initial.fingerprint, state.groups[0]).unwrap();
    let bytes = &memory.kept.records[&key];
    let record = Record::read(bytes, bytes.len(), None).unwrap();
    let mut parts = record.parts.clone();
    parts.push(Part {
        name: "text",
        bytes: b"best",
    });
    parts.sort_by_key(|part| part.name);
    let amended = encode(
        &Key {
            fingerprint: initial.fingerprint,
            kind: record.kind,
            form: record.form,
            given: record.given,
            maker: record.maker,
            bounds: record.bounds,
        },
        &parts,
    )
    .unwrap();
    assert_eq!(
        Record::read(&amended, amended.len(), None)
            .unwrap()
            .text()
            .unwrap(),
        None
    );
    memory.insert_record(amended);
    let false_text = Version {
        fingerprint: initial.fingerprint,
        record: key,
    };
    assert!(matches!(
        inspect(&memory, &false_text, &state, |_, _, _| Ok(())),
        Err(Error::Damage(_))
    ));
}

#[test]
fn b8_reader_rejects_form_valid_vectors_of_wrong_dimension_or_token_count() {
    let hashes = vec![checksum(b"x")];
    let fingerprint = checksum(b"a");
    let key = group_key(fingerprint, checksum(hashes.as_flattened())).unwrap();
    for (numbers, vectors, tokens) in [
        (1, vec![1.0], vec![2]),
        (DIMENSIONS as u32, unit(0, 1.0).to_vec(), vec![4100]),
    ] {
        let bytes = Vectors {
            maker: MAKER,
            sources: hashes.clone(),
            numbers,
            vectors,
            tokens,
            notes: None,
        }
        .encode(fingerprint)
        .unwrap();
        assert!(
            Record::read(&bytes, bytes.len(), Some(&key))
                .unwrap()
                .vectors()
                .unwrap()
                .is_some()
        );
        assert!(read_vectors(&bytes, &key).is_err());
    }
}

#[test]
fn exact_scoring_accumulates_binary64_in_component_order() {
    let axis = f32::from_bits(0x3f3504f3);
    let tiny = 1e-15_f32;
    let mut question = [0.0; DIMENSIONS];
    question[..3].copy_from_slice(&[axis, axis, tiny]);
    let mut memory = Memory::default();
    memory.add(b"one", b"a", Some("text"));
    let (mut worker, _) = session([Plan {
        vector: |_| {
            let axis = f32::from_bits(0x3f3504f3);
            let mut numbers = [0.0; DIMENSIONS];
            numbers[..3].copy_from_slice(&[axis, -axis, 1e-15_f32]);
            Vector { tokens: 2, numbers }
        },
        ..Plan::default()
    }]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let hits = search(&memory, &question, MAKER, None, 1).unwrap();
    assert_eq!(
        hits[0].score.to_bits(),
        (f64::from(tiny) * f64::from(tiny)).to_bits()
    );
}

#[test]
fn inspect_checks_every_referenced_group_exists() {
    let mut memory = Memory::default();
    let version = memory.add(b"one", b"a", Some("normal words"));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let state = memory.kept.states[b"one".as_slice()].clone();
    let key = group_key(version.fingerprint, state.groups[0]).unwrap();
    memory.kept.records.remove(&key);
    assert!(matches!(
        inspect(&memory, &version, &state, |_, _, _| Ok(())),
        Err(Error::Damage(_))
    ));
}

#[test]
fn raised_cut_parks_old_states_and_reuses_only_unchanged_groups() {
    let text = format!("{}ending", "a ".repeat(200));
    let old_sources = [
        checksum(vec!["a"; 200].join(" ").as_bytes()),
        checksum(b"ending"),
    ];
    let mut memory = Memory::default();
    let version = memory.add(b"one", b"a", Some(&text));
    let bytes = Vectors {
        maker: MAKER,
        sources: old_sources.to_vec(),
        numbers: DIMENSIONS as u32,
        vectors: unit(1, 1.0).repeat(2),
        tokens: vec![7, 7],
        notes: None,
    }
    .encode(version.fingerprint)
    .unwrap();
    let old_key = memory.insert_record(bytes);
    let old_given = checksum(old_sources.as_flattened());
    memory.kept.states.insert(
        b"one".to_vec(),
        State {
            maker: MAKER.into(),
            cut: CUT_VERSION,
            passages: 2,
            over_limit: 0,
            groups: vec![old_given],
        },
    );
    let (mut worker, _) = session([]);
    let hits = search(&memory, &unit(0, 1.0), MAKER, None, 1).unwrap();
    assert_eq!(hits.is_empty(), cut_version() != CUT_VERSION);
    let report = run(&mut memory, Some(&mut worker)).unwrap();
    let same_boundaries = cut(&text).next().unwrap().hash == old_sources[0];
    assert_eq!(report.groups_made, u64::from(!same_boundaries));
    assert_eq!(
        report.groups_found,
        u64::from(same_boundaries && cut_version() != CUT_VERSION)
    );
    assert_eq!(memory.kept.states[b"one".as_slice()].cut, cut_version());
    assert!(memory.kept.records.contains_key(&old_key));
}

/// A vector of its own for every text, so that none can stand for another unnoticed.
fn own_vector(text: &str) -> Vector {
    let word = text.split(' ').next().unwrap();
    let axis = word.bytes().fold(7, |n, b| (n * 31 + usize::from(b)) % 380);
    let mut numbers = unit(axis, 0.6);
    numbers[381] = 0.8;
    Vector {
        numbers,
        tokens: 100 + axis as u32,
    }
}

fn own() -> Plan {
    Plan {
        vector: own_vector,
        ..Plan::default()
    }
}

/// Runs over the changed place, and compares every vector with what the model says of its text.
fn changed(memory: &mut Memory, content: &[u8], labels: &[String]) -> (Report, Vec<String>) {
    memory.reopen();
    let version = memory.add(b"mail", content, Some(&text_for(labels)));
    let (mut model, journal) = session([own()]);
    let report = run(memory, Some(&mut model)).unwrap();
    assert_eq!(report.coverage.waiting(), 0);
    let mut words = Vec::new();
    inspect(
        memory,
        &version,
        &memory.kept.states[b"mail".as_slice()],
        |passage, tokens, vector| {
            let want = own_vector(&passage.text);
            assert_eq!((tokens, vector), (want.tokens, want.numbers.as_slice()));
            words.push(passage.text.split(' ').next().unwrap().to_owned());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(words, labels);
    let log = journal.borrow();
    let sent = log.requests.iter().flat_map(|r| &r.2);
    let sent = sent.map(|t| t.split(' ').next().unwrap().to_owned());
    (report, sent.collect())
}

#[test]
fn a_changed_file_sends_only_its_new_passages() {
    let mut memory = Memory::default();
    let mut labels = distinct(150);
    let (first, sent) = changed(&mut memory, b"one", &labels);
    assert_eq!((first.groups_made, sent.len()), (3, 150));

    // One more at the end, then one in front of all others, one taken out and one put twice.
    labels.push("new-last".into());
    let (report, sent) = changed(&mut memory, b"two", &labels);
    assert_eq!(sent, ["new-last"]);
    assert_eq!((report.groups_found, report.groups_made), (2, 1));
    labels.insert(0, "new-first".into());
    labels.remove(70);
    labels.push("d005".into());
    let (_, sent) = changed(&mut memory, b"three", &labels);
    assert_eq!(sent, ["new-first"]);

    // Nothing new: no request, and no model is started for it.
    labels.truncate(100);
    let (report, sent) = changed(&mut memory, b"four", &labels);
    assert!(sent.is_empty());
    assert_eq!((report.requests, report.runner_starts), (0, 0));
}

#[test]
fn an_earlier_version_that_is_gone_or_damaged_only_costs_a_request() {
    let mut memory = Memory::default();
    let labels = distinct(70);
    changed(&mut memory, b"one", &labels);
    let groups = memory.earlier_groups_of(b"one");
    memory.kept.records.remove(&groups[0]);
    memory.kept.records.get_mut(&groups[1]).unwrap()[200] ^= 1;
    let (report, sent) = changed(&mut memory, b"two", &labels);
    assert_eq!(sent.len(), 70);
    assert_eq!(report.groups_made, 2);
}

#[test]
fn passages_from_before_say_nothing_about_a_model_that_fails() {
    let mut memory = Memory::default();
    let mut labels = distinct(64);
    changed(&mut memory, b"one", &labels);
    memory.succeeded = 0;
    memory.reopen();
    labels.push("new-last".into());
    memory.add(b"mail", b"two", Some(&text_for(&labels)));
    let failing = || Plan {
        fail_text: Some(|_| true),
        ..own()
    };
    let (mut model, _) = session([failing(), failing()]);
    let report = run(&mut memory, Some(&mut model)).unwrap();
    assert_eq!((report.groups_found, report.groups_made), (1, 0));
    assert_eq!(report.coverage.waiting(), 1);
    assert_eq!(memory.succeeded, 0);
    // What was taken over stays, and only the new passage is left to ask for.
    memory.reopen();
    let (mut model, journal) = session([own()]);
    run(&mut memory, Some(&mut model)).unwrap();
    assert_eq!(journal.borrow().requests[0].2.len(), 1);
}

#[test]
fn without_a_missing_group_nobody_looks_for_earlier_versions() {
    let mut memory = Memory::default();
    let labels = distinct(3);
    changed(&mut memory, b"one", &labels);
    let asked = memory.earlier_asked;
    memory.add(b"copy", b"one", Some(&text_for(&labels)));
    memory.reopen();
    let (mut model, _) = session([own()]);
    run(&mut memory, Some(&mut model)).unwrap();
    assert_eq!(memory.earlier_asked, asked);
}
