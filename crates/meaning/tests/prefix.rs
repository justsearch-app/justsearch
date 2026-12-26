#![allow(clippy::unwrap_used, reason = "assertions on generated records")]

#[allow(dead_code)]
mod support;
use jsr_meaning::{GROUP_SIZE, MAKER, cut_version, inspect, run, search, search_code};
use support::{Memory, session, text_for, unit};

// A prefix uses the established parked-cut address space. Old readers do not mistake it
// for a finished book. New readers must cite only the groups the state actually covers.
#[test]
fn a_committed_prefix_is_searchable_but_its_unprepared_tail_is_not() {
    let mut memory = Memory::default();
    let mut labels = vec!["middle".to_owned(); GROUP_SIZE];
    labels.push("best".into());
    let text = text_for(&labels);
    let version = memory.add(b"book", b"fixture", Some(&text));
    let (mut worker, _) = session([]);
    run(&mut memory, Some(&mut worker)).unwrap();
    let question = unit(0, 1.0);
    let full = search(&memory, &question, MAKER, None, 1).unwrap();
    assert_eq!(full.len(), 1);
    assert_eq!(full[0].score, 1.0);
    let state = memory.kept.states.get_mut(b"book".as_slice()).unwrap();
    state.groups.truncate(1);
    state.passages = GROUP_SIZE as u64;
    state.over_limit = 0;
    state.cut = cut_version() | (1 << 31);
    let prefix = state.clone();
    memory
        .kept
        .codes
        .get_mut(b"book".as_slice())
        .unwrap()
        .truncate(1);
    let hits = search(&memory, &question, MAKER, None, 1).unwrap();
    assert_eq!(
        hits.len(),
        1,
        "the committed first group must be searchable before the last one"
    );
    assert!(hits[0].score < full[0].score);
    assert!(hits[0].range.end <= full[0].range.start);
    assert_eq!(
        search_code(&memory, &question, MAKER, None, 1).unwrap().0,
        hits
    );
    let mut count = 0;
    inspect(&memory, &version, &prefix, |_, _, _| {
        count += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(count, GROUP_SIZE);
    // Marking the same incomplete inventory as complete is still damage.
    let mut jammed = prefix;
    jammed.cut = cut_version();
    assert!(inspect(&memory, &version, &jammed, |_, _, _| Ok(())).is_err());
}

use jsr_meaning::{Coverage, LastTry, Ledger, Portion, Records, State, Version};
use std::collections::VecDeque;

struct Rounds {
    inner: Memory,
    list: VecDeque<(Vec<u8>, Version)>,
    stop: usize,
    known_gap: bool,
}

impl Records for Rounds {
    type Error = &'static str;
    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error> {
        self.inner.bytes(key)
    }
}

impl Ledger for Rounds {
    fn coverage(&self) -> Result<Coverage, Self::Error> {
        let mut c = self.inner.coverage()?;
        c.partial = self
            .inner
            .kept
            .states
            .values()
            .filter(|s| s.prefix())
            .count() as u64;
        c.served -= c.partial;
        Ok(c)
    }

    fn next_waiting(&mut self) -> Result<Option<(Vec<u8>, Version)>, Self::Error> {
        Ok(self.list.pop_front())
    }

    fn spread_prefixes(&self) -> bool {
        true
    }
    fn listed_preferred(&self, place: &[u8]) -> bool {
        place.starts_with(b"chosen/")
    }
    fn listed_prefix(&self, place: &[u8]) -> usize {
        self.inner
            .kept
            .states
            .get(place)
            .filter(|s| s.prefix())
            .map_or(0, |s| s.groups.len())
    }
    fn blocked_before_text(&self, _: &[u8], _: &Version) -> Result<bool, Self::Error> {
        Ok(self.known_gap)
    }
    fn interrupted(&self) -> bool {
        self.inner.snapshots.len() >= self.stop
    }
    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<(), Self::Error> {
        self.inner.keep(key, bytes)
    }
    fn serve(
        &mut self,
        place: &[u8],
        state: State,
        codes: &[Vec<u8>],
    ) -> Result<bool, Self::Error> {
        self.inner.serve(place, state, codes)
    }
    fn tried(&mut self, place: &[u8], last: LastTry) -> Result<bool, Self::Error> {
        self.inner.tried(place, last)
    }
    fn portion(&self) -> Portion {
        self.inner.portion()
    }
    fn commit(&mut self) -> Result<(), Self::Error> {
        self.inner.commit()
    }
}

#[test]
fn two_books_can_be_found_together_before_either_finishes_and_resume_reuses_the_work() {
    fn fixture() -> (Memory, VecDeque<(Vec<u8>, Version)>) {
        let mut mem = Memory::default();
        let mut places = VecDeque::new();
        for name in ["atlas", "primer"] {
            let labels: Vec<_> = (0..(2 * GROUP_SIZE))
                .map(|i| format!("{name}{i:03}"))
                .chain(["best".to_owned()])
                .collect();
            let version = mem.add(name.as_bytes(), name.as_bytes(), Some(&text_for(&labels)));
            places.push_back((name.as_bytes().to_vec(), version));
        }
        (mem, places)
    }
    let (inner, list) = fixture();
    let mut cut = Rounds {
        inner,
        list: list.clone(),
        stop: 2,
        known_gap: false,
    };
    let (mut model, _) = session([]);
    let first = run(&mut cut, Some(&mut model)).unwrap();
    assert_eq!(
        (
            first.groups_made,
            first.coverage.partial,
            first.coverage.served,
            first.coverage.waiting(),
            first.coverage.passages
        ),
        (2, 2, 0, 2, 128)
    );
    for (name, version) in &list {
        let state = &cut.inner.kept.states[name];
        assert!(state.prefix());
        assert_eq!(state.groups.len(), 1);
        inspect(&cut, version, state, |_, _, _| Ok(())).unwrap();
    }
    let old_groups = cut.inner.kept.records.clone();
    cut.stop = usize::MAX;
    cut.list = list;
    // New worker and traversal simulate the next ordinary run, not a held runner.
    let (mut next, _) = session([]);
    let done = run(&mut cut, Some(&mut next)).unwrap();
    assert_eq!(
        (
            done.groups_made,
            done.coverage.partial,
            done.coverage.served,
            done.coverage.waiting()
        ),
        (4, 0, 2, 0)
    );
    for (key, bytes) in old_groups {
        assert_eq!(cut.inner.kept.records[&key], bytes);
    }
    let (mut clean, _) = fixture();
    let (mut full, _) = session([]);
    run(&mut clean, Some(&mut full)).unwrap();
    assert_eq!(cut.inner.kept.states, clean.kept.states);
    assert_eq!(cut.inner.kept.codes, clean.kept.codes);
    assert_eq!(cut.inner.kept.records, clean.kept.records);
    let q = unit(0, 1.0);
    assert_eq!(
        search_code(&cut.inner, &q, MAKER, None, 2).unwrap(),
        search_code(&clean, &q, MAKER, None, 2).unwrap()
    );
}

#[test]
fn a_deferred_book_is_not_counted_as_reached_before_its_next_group() {
    let mut inner = Memory::default();
    let mut list = VecDeque::new();
    for name in ["atlas", "primer"] {
        let labels: Vec<_> = (0..(2 * GROUP_SIZE))
            .map(|i| format!("{name}{i:03}"))
            .collect();
        let version = inner.add(name.as_bytes(), name.as_bytes(), Some(&text_for(&labels)));
        list.push_back((name.as_bytes().to_vec(), version));
    }
    let mut cut = Rounds {
        inner,
        list: list.clone(),
        stop: 2,
        known_gap: false,
    };
    let (mut model, _) = session([]);
    let first = run(&mut cut, Some(&mut model)).unwrap();
    assert_eq!(first.coverage.partial, 2);
    let name = b"third";
    let labels: Vec<_> = (0..(2 * GROUP_SIZE))
        .map(|i| format!("third{i:03}"))
        .collect();
    let version = cut.inner.add(name, name, Some(&text_for(&labels)));
    list.push_back((name.to_vec(), version));
    cut.list = list;
    cut.stop = 3;
    let (mut next, _) = session([]);
    let r = run(&mut cut, Some(&mut next)).unwrap();
    assert_eq!(r.coverage.partial, 3);
    assert_eq!(r.groups_made, 1);
    assert_eq!(
        r.not_reached, 2,
        "both older prefixes were deferred, not advanced"
    );
}

#[test]
fn preferred_books_keep_their_next_groups_before_any_ordinary_folder() {
    let mut inner = Memory::default();
    let names: [&[u8]; 3] = [b"chosen/atlas", b"chosen/primer", b"rest/short"];
    let mut list = VecDeque::new();
    for (i, &name) in names.iter().enumerate() {
        let count = if i < 2 { 2 * GROUP_SIZE + 1 } else { 1 };
        let labels: Vec<_> = (0..count).map(|n| format!("file{i}part{n:03}")).collect();
        let version = inner.add(name, name, Some(&text_for(&labels)));
        list.push_back((name.to_vec(), version));
    }
    let mut cut = Rounds {
        inner,
        list: list.clone(),
        stop: 2,
        known_gap: false,
    };
    let (mut worker, _) = session([]);
    run(&mut cut, Some(&mut worker)).unwrap();
    for name in &names[..2] {
        assert_eq!(cut.inner.kept.states[*name].groups.len(), 1);
    }
    assert!(!cut.inner.kept.states.contains_key(names[2]));

    // A fresh bounded pass finds the two partial books, and also has an
    // untouched short file ready. The former should get the next two commits.
    cut.list = list.clone();
    cut.stop += 2;
    let (mut worker, _) = session([]);
    let report = run(&mut cut, Some(&mut worker)).unwrap();
    assert_eq!(report.groups_made, 2);
    for name in &names[..2] {
        assert_eq!(
            cut.inner.kept.states[*name].groups.len(),
            2,
            "the preferred book yielded to an ordinary folder"
        );
    }
    assert!(!cut.inner.kept.states.contains_key(names[2]));

    cut.list = list;
    cut.stop = usize::MAX;
    let (mut worker, _) = session([]);
    let report = run(&mut cut, Some(&mut worker)).unwrap();
    assert_eq!((report.coverage.served, report.coverage.partial), (3, 0));
}

#[test]
fn one_retained_key_can_complete_two_positions_of_an_interrupted_book() {
    use support::Script;

    let text = text_for(&vec!["repeat".to_owned(); 2 * GROUP_SIZE]);
    let mut inner = Memory::default();
    let key = b"book".to_vec();
    let version = inner.add(&key, b"repeat-book", Some(&text));
    let list = VecDeque::from([(key.clone(), version.clone())]);
    let mut interrupted = Rounds {
        inner,
        list: list.clone(),
        stop: 1,
        known_gap: false,
    };
    let (mut model, _) = session([]);
    let report = run(&mut interrupted, Some(&mut model)).unwrap();
    assert_eq!((report.coverage.partial, report.groups_made), (1, 1));
    let old = interrupted.inner.kept.clone();
    assert_eq!(interrupted.inner.vector_count(), 1);
    assert_eq!(old.states[&key].groups.len(), 1);

    interrupted.list = list;
    interrupted.stop = usize::MAX;
    interrupted.inner.reopen();
    let report = run::<_, Script>(&mut interrupted, None).unwrap();
    assert_eq!(
        (
            report.groups_found,
            report.groups_made,
            report.runner_starts
        ),
        (2, 0, 0)
    );
    assert_eq!((report.coverage.served, report.coverage.partial), (1, 0));
    let saved = &interrupted.inner.kept;
    let state = &saved.states[&key];
    assert!(state.complete());
    assert_eq!(state.groups, vec![old.states[&key].groups[0]; 2]);
    assert_eq!(saved.codes[&key], vec![old.codes[&key][0].clone(); 2]);
    assert_eq!(saved.records, old.records);

    let mut passages = Vec::new();
    inspect(&interrupted, &version, state, |part, _, _| {
        passages.push(part.range.clone());
        Ok(())
    })
    .unwrap();
    assert_eq!(passages.len(), GROUP_SIZE * 2);
    assert!(passages[GROUP_SIZE - 1].end < passages[GROUP_SIZE].start);
}

#[test]
fn a_failed_start_does_not_open_a_book_with_a_proved_gap() {
    use jsr_meaning::{Closing, LaunchError, StageStatus};
    use support::Plan;

    let mut inner = Memory::default();
    let labels: Vec<_> = (0..(2 * GROUP_SIZE)).map(|i| format!("p{i:03}")).collect();
    let key = b"book".to_vec();
    let version = inner.add(&key, b"book-with-gap", Some(&text_for(&labels)));
    let list = VecDeque::from([(key.clone(), version)]);
    let mut cut = Rounds {
        inner,
        list: list.clone(),
        stop: 1,
        known_gap: false,
    };
    let (mut worker, _) = session([]);
    run(&mut cut, Some(&mut worker)).unwrap();
    let kept = cut.inner.kept.clone();
    assert!(kept.states[&key].prefix());

    cut.stop = usize::MAX;
    cut.list = list;
    cut.inner.reopen();
    cut.known_gap = true;
    let (mut refused, _) = session([Plan {
        launch_error: Some(LaunchError {
            started: false,
            reason: "fixture runtime missing".into(),
            closing: Closing::Clean,
        }),
        ..Plan::default()
    }]);
    let report = run(&mut cut, Some(&mut refused)).unwrap();
    assert!(
        matches!(report.stage, StageStatus::Unavailable(reason) if reason.contains("fixture runtime missing"))
    );
    assert_eq!(
        cut.inner.reads.get(),
        0,
        "a proved gap must not require opening the book when the model cannot start"
    );
    assert_eq!(cut.inner.kept.states, kept.states);
    assert_eq!(cut.inner.kept.codes, kept.codes);
    assert_eq!(cut.inner.kept.records, kept.records);
}
