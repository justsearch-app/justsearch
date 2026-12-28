//! A routine light look must not read one pointer block per waiting file.
use super::*;
use jsr_meaning::{DIMENSIONS, MAKER, group_key, groups};
use jsr_store::memory::MemoryDisk;

fn light(files: u64) -> Result<Engine> {
    on_disk(files, Arc::new(MemoryDisk::new()))
}

fn on_disk(files: u64, disk: Arc<MemoryDisk>) -> Result<Engine> {
    let mut engine = Engine::on_disk(disk, Options::default())?;
    engine.run(
        &[PathBuf::from("light")],
        &GeneratedSource { files, changed: 0 },
        &mut std::io::sink(),
    )?;
    engine.slice = Some(Slice::new(
        crate::RunBounds::default(),
        true,
        1,
        Instant::now(),
        BTreeMap::new(),
        || false,
        |_| Ok(()),
    )?);
    Ok(engine)
}

#[test]
fn missing_vectors_do_not_read_one_block_per_file() -> Result<()> {
    let files = 512;
    let mut engine = light(files)?;
    let before = engine.writer.reader().stats()?;
    let commit = engine.writer.commit_number();
    let report = engine.meaning_all(&mut std::io::sink())?;
    let cost = engine.writer.reader().stats()? - before;
    assert_eq!(report.not_reached, files);
    assert_eq!(report.coverage.waiting(), files);
    assert_eq!(report.runner_starts, 0);
    assert_eq!(engine.writer.commit_number(), commit);
    // Allow a place walk and pointer blocks, not one block per fingerprint.
    // No limit on elapsed time.
    assert!(cost.read_bytes < files * 2048, "{cost:?}");
    assert!(cost.read_calls < files / 2, "{cost:?}");
    Ok(())
}

#[test]
fn another_light_pass_finds_a_newly_retained_vector_without_a_serving_place() -> Result<()> {
    let mut engine = light(64)?;
    let first = engine.meaning_all(&mut std::io::sink())?;
    assert_eq!(first.not_reached, 64);
    let (key, raw) = engine
        .writer
        .reader()
        .range(Some(b"p"), Some(b"q"), 64)?
        .pop()
        .ok_or_else(|| damage("fixture has no place"))?;
    let served = Place::decode(&raw)?
        .served
        .ok_or_else(|| damage("unserved fixture"))?;
    let text = stored_answer(engine.writer.reader(), &served.record)?;
    let group = groups(text.text()?)
        .next()
        .ok_or_else(|| damage("empty fixture"))?;
    let fp = served.meaning_version()?.fingerprint;
    let vector_key = group_key(fp, group.given)?;
    let mut vector = vec![0.0; DIMENSIONS];
    vector[0] = 1.0;
    let bytes = jsr_record::Vectors {
        maker: MAKER,
        sources: group.sources,
        numbers: DIMENSIONS as u32,
        vectors: vector,
        tokens: vec![2],
        notes: None,
    }
    .encode(fp)
    .map_err(|error| damage(error.0))?;
    // The group exists, but no place has yet served it. Coverage alone
    // therefore cannot tell us whether the light pass has work to do.
    engine.writer.add_record(&bytes)?;
    engine.retain_record(&vector_key, Some(bytes.len() as u64))?;
    engine.dirty = true;
    engine.commit(&mut std::io::sink())?;
    assert_eq!(engine.summary.meaning_coverage().served, 0);
    let report = engine.meaning_all(&mut std::io::sink())?;
    assert_eq!(report.coverage.served, 1);
    assert_eq!(report.groups_found, 1);
    assert_eq!(report.groups_made, 0);
    assert_eq!(report.runner_starts, 0);
    assert_eq!(report.not_reached, 63);
    let updated = engine
        .writer
        .reader()
        .get(&key)?
        .ok_or_else(|| damage("fixture lost"))?;
    let served = Place::decode(&updated)?
        .served
        .ok_or_else(|| damage("unserved fixture"))?;
    assert!(served.meaning.as_ref().is_some_and(State::current));
    engine.writer.reader().check()
}

#[test]
fn an_interrupted_lookup_is_retried_on_the_next_light_pass() -> Result<()> {
    let mut engine = light(64)?;
    engine
        .slice
        .as_ref()
        .ok_or_else(|| damage("no slice"))?
        .test_expire();
    let report = engine.meaning_all(&mut std::io::sink())?;
    assert_eq!(report.coverage.waiting(), 64);
    engine.slice = Some(Slice::new(
        crate::RunBounds::default(),
        true,
        2,
        Instant::now(),
        BTreeMap::new(),
        || false,
        |_| Ok(()),
    )?);
    let next = engine.meaning_all(&mut std::io::sink())?;
    assert_eq!(next.not_reached, 64);
    assert_eq!(next.runner_starts, 0);
    Ok(())
}

#[test]
fn light_reuse_does_not_visit_a_disjoint_pointer_page() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let mut engine = on_disk(1, disk.clone())?;
    engine.writer.rewrite_table()?;
    let outside = [0; 32];
    assert!(engine.writer.reader().record_keys(&outside)?.is_empty());
    let bytes = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: outside,
            kind: "retained",
            form: 1,
            given: b"",
            maker: b"fixture",
            bounds: b"",
        },
        &[],
    )
    .map_err(|e| damage(e.0))?;
    engine.writer.add_record(&bytes)?;
    engine.writer.commit()?;
    let fresh = engine.writer.reader().levels()?;
    assert_eq!(fresh[0].0, 0);
    disk.fixture().change(&fresh[0].1, 64)?;
    let report = engine.meaning_all(&mut std::io::sink())?;
    assert_eq!(report.not_reached, 1);
    assert!(engine.writer.reader().check().is_err());
    Ok(())
}

struct Books {
    files: u64,
    body: Vec<u8>,
}

impl Books {
    fn new(files: u64, passages: usize) -> Self {
        Self {
            files,
            body: (0..passages)
                .map(|n| format!("section{n:02} ").repeat(200))
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes(),
        }
    }
}

impl Source for Books {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        let size = self.body.len() as u64 + 13;
        Ok(Box::new((0..self.files).map(move |i| {
            Ok(SourceEvent::File(SourceFile {
                path: format!("book-{i:04}.txt").into_bytes(),
                mtime: 1,
                size,
            }))
        })))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
        assert_eq!(path.len(), 13);
        let mut body = self.body.clone();
        body.extend_from_slice(path);
        Ok(Input::Generated(body))
    }
}

fn light_meaning(engine: &mut Engine, n: u64, light: bool) -> Result<(Report, u64)> {
    engine.slice = Some(Slice::new(
        crate::RunBounds::default(),
        light,
        n,
        Instant::now(),
        BTreeMap::new(),
        || false,
        |_| Ok(()),
    )?);
    MEANING_TEXT_READS.set(0);
    let report = engine.meaning_all(&mut std::io::sink())?;
    Ok((report, MEANING_TEXT_READS.get()))
}

fn fixture_vector(
    version: &Version,
    group: &jsr_meaning::Group,
) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let count = group.passages.len();
    let mut one = vec![0.0; DIMENSIONS];
    one[0] = 1.0;
    let vectors = jsr_record::Vectors {
        maker: MAKER,
        sources: group.sources.clone(),
        numbers: DIMENSIONS as u32,
        vectors: one.repeat(count),
        tokens: vec![2; count],
        notes: None,
    };
    let key = group_key(version.fingerprint, group.given)?;
    let bytes = vectors
        .encode(version.fingerprint)
        .map_err(|e| damage(e.0))?;
    let row = jsr_meaning::code::group_value(&key, vectors.vectors.as_chunks::<DIMENSIONS>().0)?;
    Ok((key, bytes, row))
}

#[test]
fn untouched_partial_books_are_not_read_and_recovery_advances_once() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let size = jsr_meaning::GROUP_SIZE;
    let mut sink = std::io::sink();
    engine.run(
        &[PathBuf::from("books")],
        &Books::new(1, size * 3 + 2),
        &mut sink,
    )?;
    let (place, raw) = engine
        .writer
        .reader()
        .range(Some(b"p"), Some(b"q"), 1)?
        .pop()
        .ok_or_else(|| damage("missing book"))?;
    let served = Place::decode(&raw)?
        .served
        .ok_or_else(|| damage("missing book text"))?;
    let version = served.meaning_version()?;
    let text = stored_answer(engine.writer.reader(), &served.record)?;
    let groups = groups(text.text()?).collect::<Vec<_>>();
    assert_eq!(groups.len(), 4);
    let first = fixture_vector(&version, &groups[0])?;
    let second = fixture_vector(&version, &groups[1])?;
    let third = fixture_vector(&version, &groups[2])?;
    let tail = fixture_vector(&version, &groups[3])?;
    let witness = crate::meaning::continuation_key(&place);
    {
        let mut ledger = MeaningLedger {
            engine: &mut engine,
            out: &mut sink,
            folders: Vec::new().into_iter(),
            page: None,
            turn: Turn::Listed,
            long: VecDeque::new(),
            summary_bytes: 0,
            replaced: None,
        };
        ledger.keep(&first.0, first.1)?;
        // A wrong composition, copy, or an earlier runner may leave later retained work.
        // Its existence does not prove that the *next* group is available.
        ledger.keep(&tail.0, tail.1)?;
        assert!(ledger.serve_prefix(
            &place,
            State {
                maker: MAKER.into(),
                cut: jsr_meaning::prefix_cut(),
                passages: size as u64,
                over_limit: 0,
                groups: vec![groups[0].given],
            },
            &[first.2],
            groups[1].given
        )?);
        ledger.commit()?;
    }
    let keep = engine
        .writer
        .reader()
        .get(&witness)?
        .ok_or(damage("missing witness"))?;
    let orphan = crate::meaning::continuation_key(b"a place dropped by the older writer");
    engine.writer.put(&orphan, &keep)?;
    engine.writer.commit()?;
    engine.forget()?;
    assert!(
        engine.writer.reader().get(&orphan)?.is_none(),
        "forget did not retire an old orphan"
    );
    assert_eq!(engine.writer.reader().get(&witness)?, Some(keep.clone()));
    {
        let index = crate::Index::reader(Reader::open(disk.clone(), options.store())?)?;
        let mut listing = Vec::new();
        index.list(&mut listing)?;
        assert!(
            listing
                .windows(b"\"partial\":true".len())
                .any(|x| x == b"\"partial\":true"),
            "the normal file listing must label the book as partial"
        );
        index.check()?;
    }
    let mut wrong = keep.clone();
    wrong[63] ^= 1;
    engine.writer.put(&witness, &wrong)?;
    engine.writer.commit()?;
    let index = crate::Index::reader(Reader::open(disk.clone(), options.store())?)?;
    let error = index
        .check()
        .err()
        .ok_or(damage("wrong next group passed index check"))?;
    assert!(
        error.to_string().contains("meaning continuation disagrees"),
        "{error}"
    );
    drop(index);
    engine.writer.put(&witness, &keep)?;
    engine.writer.commit()?;
    drop(engine);
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let before = engine.writer.commit_number();
    let (first_pass, first_reads) = light_meaning(&mut engine, 1, true)?;
    assert_eq!(
        first_reads, 0,
        "an unchanged prefix must not reopen its text"
    );
    assert_eq!(
        (first_pass.not_reached, first_pass.coverage.partial),
        (1, 1)
    );
    assert_eq!(engine.writer.commit_number(), before);
    let (no_model, no_model_reads) = light_meaning(&mut engine, 2, false)?;
    assert_eq!(no_model_reads, 0);
    assert!(matches!(
        no_model.stage,
        jsr_meaning::StageStatus::Unavailable(_)
    ));

    // The writer survived just long enough to keep group two, not publish its place.
    engine.keep_record(&second.1)?;
    engine.commit(&mut sink)?;
    drop(engine);
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let (carry, carry_reads) = light_meaning(&mut engine, 3, true)?;
    assert_eq!(carry_reads, 1);
    assert_eq!(
        (
            carry.coverage.partial,
            carry.coverage.passages,
            carry.groups_made,
            carry.runner_starts
        ),
        (1, (size * 2) as u64, 0, 0)
    );
    let before = engine.writer.commit_number();
    let (_, unchanged_reads) = light_meaning(&mut engine, 4, true)?;
    assert_eq!(
        unchanged_reads, 0,
        "after advancing, remember the later exact gap"
    );
    assert_eq!(engine.writer.commit_number(), before);
    engine.keep_record(&third.1)?;
    engine.commit(&mut sink)?;
    drop(engine);
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let (complete, reads) = light_meaning(&mut engine, 5, true)?;
    assert_eq!(reads, 1);
    assert_eq!(
        (
            complete.coverage.served,
            complete.coverage.partial,
            complete.groups_found
        ),
        (1, 0, 4)
    );
    assert_eq!((complete.groups_made, complete.runner_starts), (0, 0));
    assert!(engine.writer.reader().get(&witness)?.is_none());
    crate::Index::reader(Reader::open(disk, options.store())?)?.check()?;
    Ok(())
}

/// An opt-in CPU/record-read measurement, not a timed correctness check.
/// All books have served only one group and still have text after it locally.
#[test]
#[ignore = "isolated large-library light-run measurement; use a shared measure turn"]
#[cfg(target_os = "linux")]
fn time_a_light_pass_over_a_thousand_existing_prefixes() -> Result<()> {
    fn cpu_ns() -> Result<u64> {
        std::fs::read_to_string("/proc/thread-self/schedstat")?
            .split_whitespace()
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or(damage("missing thread CPU clock"))
    }
    let source = Books::new(1_000, 66);
    let mut e = Engine::on_disk(Arc::new(MemoryDisk::new()), Options::default())?;
    let mut sink = std::io::sink();
    e.run(&[PathBuf::from("books")], &source, &mut sink)?;
    let rows = e.writer.reader().range(Some(b"p"), Some(b"q"), 1_001)?;
    assert_eq!(rows.len(), 1_000);
    let dim = jsr_meaning::DIMENSIONS;
    let n = jsr_meaning::GROUP_SIZE;
    let mut one = vec![0.0; dim];
    one[0] = 1.0;
    let mut ledger = MeaningLedger {
        engine: &mut e,
        out: &mut sink,
        folders: Vec::new().into_iter(),
        page: None,
        turn: Turn::Listed,
        long: VecDeque::new(),
        summary_bytes: 0,
        replaced: None,
    };
    for (i, (place, raw)) in rows.iter().enumerate() {
        let served = Place::decode(raw)?.served.ok_or(damage("missing book"))?;
        let version = served.meaning_version()?;
        let text = stored_answer(ledger.engine.writer.reader(), &served.record)?;
        let mut groups = groups(text.text()?);
        let first = groups.next().ok_or(damage("empty first group"))?;
        assert_eq!(first.passages.len(), n);
        let next = groups.next().ok_or(damage("empty next group"))?.given;
        let vectors = jsr_record::Vectors {
            maker: MAKER,
            sources: first.sources,
            numbers: dim as u32,
            vectors: one.repeat(n),
            tokens: vec![2; n],
            notes: None,
        };
        let key = group_key(version.fingerprint, first.given)?;
        let bytes = vectors
            .encode(version.fingerprint)
            .map_err(|e| damage(e.0))?;
        let value =
            jsr_meaning::code::group_value(&key, vectors.vectors.as_chunks::<DIMENSIONS>().0)?;
        ledger.keep(&key, bytes)?;
        assert!(ledger.serve_prefix(
            place,
            State {
                maker: MAKER.into(),
                cut: jsr_meaning::prefix_cut(),
                passages: n as u64,
                over_limit: 0,
                groups: vec![first.given],
            },
            &[value],
            next,
        )?);
        if i % 64 == 63 {
            ledger.commit()?;
        }
    }
    ledger.commit()?;
    let c = e.summary.meaning_coverage();
    assert_eq!((c.served, c.partial, c.waiting()), (0, 1_000, 1_000));
    for number in 1..=3 {
        e.slice = Some(Slice::new(
            crate::RunBounds::default(),
            true,
            number,
            Instant::now(),
            BTreeMap::new(),
            || false,
            |_| Ok(()),
        )?);
        let old = e.writer.reader().stats()?;
        let before = e.writer.commit_number();
        let wall = Instant::now();
        let cpu = cpu_ns()?;
        MEANING_TEXT_READS.set(0);
        let coverage = e.meaning_all(&mut sink)?;
        let used = cpu_ns()? - cpu;
        let cost = e.writer.reader().stats()? - old;
        assert_eq!(coverage.groups_found, 0);
        assert_eq!(MEANING_TEXT_READS.get(), 0);
        assert_eq!((coverage.groups_made, coverage.runner_starts), (0, 0));
        assert_eq!(e.writer.commit_number(), before);
        println!(
            "light prefixes=1000 turn={number} wall_s={:.3} thread_cpu_s={:.3} record_read_bytes={} read_calls={} reused={} committed=false text_reads={}",
            wall.elapsed().as_secs_f64(),
            used as f64 / 1e9,
            cost.read_bytes,
            cost.read_calls,
            coverage.groups_found,
            MEANING_TEXT_READS.get()
        );
    }
    Ok(())
}

#[path = "light_paths_tests.rs"]
mod moved_books;
