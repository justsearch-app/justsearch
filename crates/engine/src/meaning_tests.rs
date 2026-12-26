use super::*;
use jsr_meaning::{DIMENSIONS, MAKER, cut_version, group_key, groups};
use jsr_record::Vectors;
use jsr_store::memory::MemoryDisk;

const ROOT: &str = "code-tests";

fn run(engine: &mut Engine, files: u64, changed: u64) -> Result<()> {
    engine.run(
        &[PathBuf::from(ROOT)],
        &GeneratedSource { files, changed },
        &mut std::io::sink(),
    )?;
    Ok(())
}

fn seed(files: u64) -> Result<(Arc<MemoryDisk>, Engine)> {
    let disk = Arc::new(MemoryDisk::new());
    let mut engine = Engine::on_disk(disk.clone(), Options::default())?;
    run(&mut engine, files, 0)?;
    Ok((disk, engine))
}

fn place_rows(engine: &Engine) -> Result<Vec<(Vec<u8>, Place)>> {
    engine
        .writer
        .reader()
        .range(Some(b"p"), Some(b"q"), 4)?
        .into_iter()
        .map(|(key, row)| Ok((key, Place::decode(&row)?)))
        .collect()
}

fn first_place(engine: &Engine) -> Result<(Vec<u8>, Place)> {
    place_rows(engine)?
        .into_iter()
        .next()
        .ok_or_else(|| damage("test place"))
}

fn vector(engine: &Engine, place: &Place, component: usize) -> Result<(State, Vec<u8>, Vec<u8>)> {
    let served = place
        .served
        .as_ref()
        .ok_or_else(|| damage("test served version"))?;
    let answer = stored_answer(engine.writer.reader(), &served.record)?;
    let group = groups(answer.text()?)
        .next()
        .ok_or_else(|| damage("test passage group"))?;
    let version = served.meaning_version()?;
    let key = group_key(version.fingerprint, group.given)?;
    let mut vector = vec![0.0; DIMENSIONS];
    vector[component] = 1.0;
    let record = Vectors {
        maker: MAKER,
        sources: group.sources,
        numbers: DIMENSIONS as u32,
        vectors: vector,
        tokens: vec![2],
        notes: None,
    };
    let bytes = record
        .encode(version.fingerprint)
        .map_err(|error| damage(error.0))?;
    let state = State {
        maker: MAKER.into(),
        cut: cut_version(),
        passages: 1,
        over_limit: 0,
        groups: vec![group.given],
    };
    Ok((state, key, bytes))
}

fn keep(engine: &mut Engine, key: &[u8], bytes: &[u8]) -> Result<()> {
    engine.writer.add_record(bytes)?;
    engine.retain_record(key, Some(bytes.len() as u64))?;
    engine.dirty = true;
    Ok(())
}

fn serve_kept(engine: &mut Engine) -> Result<()> {
    engine.commit(&mut std::io::sink())?;
    engine.kept_directly = true;
    engine.meaning_all(&mut std::io::sink())?;
    Ok(())
}

fn code_rows(engine: &Engine) -> Result<BTreeMap<Vec<u8>, Vec<u8>>> {
    Ok(engine
        .writer
        .reader()
        .range(Some(b"m"), Some(b"n"), 4)?
        .into_iter()
        .collect())
}

#[test]
fn code_rows_follow_place_changes() -> Result<()> {
    let (disk, mut engine) = seed(3)?;
    for (_, place) in place_rows(&engine)? {
        let (_, key, bytes) = vector(&engine, &place, 0)?;
        keep(&mut engine, &key, &bytes)?;
    }
    serve_kept(&mut engine)?;
    assert_eq!(code_rows(&engine)?.len(), 3);
    let (key, old) = first_place(&engine)?;
    let mut touched = old.clone();
    touched.mtime += 1;
    let served = old
        .served
        .as_ref()
        .ok_or_else(|| damage("test served version"))?;
    decide::whole_version(
        &mut touched,
        served.fingerprint.clone(),
        served.record.clone(),
        served.lengths,
    )?;
    engine.put(&key, Some(&old), Some(&touched), None, None)?;
    engine.commit(&mut std::io::sink())?;
    assert_eq!(engine.code_rows_written, 3, "touch rewrote a code row");
    assert_eq!(engine.code_rows_deleted, 0, "touch deleted a code row");
    run(&mut engine, 2, 1)?;
    assert_eq!(
        code_rows(&engine)?.len(),
        1,
        "edit and removal each retire one row"
    );
    assert_eq!(engine.code_rows_deleted, 2);
    let index = crate::Index::reader(Reader::open(disk, engine.options.store())?)?;
    index.check()?;
    Ok(())
}

fn ledger<'a>(engine: &'a mut Engine, out: &'a mut dyn Write) -> MeaningLedger<'a> {
    MeaningLedger {
        engine,
        out,
        folders: Vec::new().into_iter(),
        page: None,
        turn: Turn::Listed,
        long: VecDeque::new(),
        summary_bytes: 0,
    }
}

#[test]
fn code_rows_charge_the_portion() -> Result<()> {
    let (_, mut engine) = seed(1)?;
    let (key, place) = first_place(&engine)?;
    let (state, record, bytes) = vector(&engine, &place, 0)?;
    let vectors = jsr_meaning::read_vectors(&bytes, &record)?;
    let value =
        jsr_meaning::code::group_value(&record, vectors.vectors.as_chunks::<DIMENSIONS>().0)?;
    let mut out = std::io::sink();
    let mut ledger = ledger(&mut engine, &mut out);
    assert!(ledger.serve(&key, state, std::slice::from_ref(&value))?);
    let staged = ledger.portion().staged_bytes;
    let summary = ledger.summary_bytes;
    engine.commit(&mut out)?;
    let expected =
        key.len() + first_place(&engine)?.1.encode().len() + summary + key.len() + 36 + value.len();
    assert_eq!(staged, expected);
    Ok(())
}

struct LongPath(Vec<u8>);

impl Source for LongPath {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>>>> {
        Ok(Box::new(std::iter::once(Ok(SourceEvent::File(
            SourceFile {
                path: self.0.clone(),
                size: 4,
                mtime: 1,
            },
        )))))
    }

    fn open(&self, _: &Folder, _: &[u8]) -> std::io::Result<Input> {
        Ok(Input::Generated(b"test".to_vec()))
    }
}

#[test]
fn code_place_checks_admission_first() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let mut path = b"dir/".repeat(740);
    path.extend(b"one.txt");
    let mut out = std::io::sink();
    let boundary = model::place_key(1, &path).len() + 36;
    engine.writer.commit()?;
    let other_disk = Arc::new(MemoryDisk::new());
    other_disk.prepare()?;
    let temporary = Writer::open(other_disk, options.store())?;
    drop(std::mem::replace(&mut engine.writer, temporary));
    let tight = jsr_store::Options {
        block_bytes: 256,
        max_item_bytes: boundary,
        ..options.store()
    };
    engine.writer = Writer::open(disk.clone(), tight.clone())?;
    engine.run(&[PathBuf::from(ROOT)], &LongPath(path), &mut out)?;
    let (key, place) = first_place(&engine)?;
    let (state, record, bytes) = vector(&engine, &place, 0)?;
    let vectors = jsr_meaning::read_vectors(&bytes, &record)?;
    let value =
        jsr_meaning::code::group_value(&record, vectors.vectors.as_chunks::<DIMENSIONS>().0)?;
    keep(&mut engine, &record, &bytes)?;
    engine.commit(&mut out)?;
    let mut ledger = ledger(&mut engine, &mut out);
    assert!(!ledger.serve(&key, state.clone(), &[value])?);
    assert_eq!(ledger.coverage()?.served, 0);
    assert_eq!(ledger.portion().staged_bytes, 0);

    let mut damaged = place;
    damaged
        .served
        .as_mut()
        .ok_or_else(|| damage("test served version"))?
        .meaning = Some(state);
    engine.writer.put(&key, &damaged.encode())?;
    engine.writer.commit()?;
    let index = crate::Index::reader(Reader::open(disk, tight)?)?;
    assert!(matches!(index.check(), Err(error) if error.kind == Kind::Damaged));
    Ok(())
}

#[test]
fn code_check_recomputes_values() -> Result<()> {
    let (disk, mut engine) = seed(1)?;
    let (_, place) = first_place(&engine)?;
    let (_, key, bytes) = vector(&engine, &place, 0)?;
    keep(&mut engine, &key, &bytes)?;
    serve_kept(&mut engine)?;
    let (row, mut value) = code_rows(&engine)?
        .into_iter()
        .next()
        .ok_or_else(|| damage("test code row"))?;
    value[80..88].copy_from_slice(&0.9f64.to_le_bytes());
    engine.writer.put(&row, &value)?;
    engine.writer.commit()?;
    let index = crate::Index::reader(Reader::open(disk, engine.options.store())?)?;
    assert!(matches!(index.check(), Err(error) if error.kind == Kind::Damaged));
    Ok(())
}

#[test]
fn forget_rewrites_after_compacting_pieces() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let options = Options {
        small: true,
        ..Options::default()
    };
    let mut engine = Engine::on_disk(disk, options)?;
    run(&mut engine, 3, 0)?;
    let original = engine.writer.reader().pieces()?;
    // Leave a partially marked piece below the ordinary upkeep threshold.
    run(&mut engine, 2, 0)?;
    assert_eq!(engine.writer.reader().pieces()?, original);
    // Keep an unrelated key range in its own runs. The upkeep of the marks'
    // deletions cannot then conceal a full rewrite that ran too early.
    for key in [b"z1", b"z2", b"z3"] {
        engine.writer.put(key, &[0; 2048])?;
    }
    engine.writer.commit()?;
    engine.forget()?;
    let reader = engine.writer.reader();
    assert_ne!(
        reader.pieces()?,
        original,
        "forget must compact the partial piece"
    );
    let prefix = format!("run-{:020}-", reader.commit_number());
    let files = reader.files()?;
    assert!(files.iter().any(|(kind, _, _)| kind == "run"));
    assert!(
        files
            .iter()
            .all(|(kind, name, _)| kind != "run" || name.starts_with(&prefix))
    );
    Ok(())
}

#[test]
fn forget_counts_pinned_table_files() -> Result<()> {
    let (disk, mut engine) = seed(1)?;
    let pin = Reader::open(disk, engine.options.store())?;
    let (_, _, held) = engine.forget()?;
    let current = engine.writer.reader().files()?;
    let expected = pin
        .files()?
        .into_iter()
        .filter(|file| file.0 == "run" && !current.contains(file))
        .map(|(_, _, bytes)| bytes)
        .sum::<u64>();
    assert!(expected > 0);
    assert_eq!(held, expected);
    drop(pin);
    assert_eq!(engine.forget()?.2, 0);
    Ok(())
}

#[test]
fn ranking_words_does_not_read_code_rows() -> Result<()> {
    let (disk, mut engine) = seed(2)?;
    for (_, place) in place_rows(&engine)? {
        let (_, key, bytes) = vector(&engine, &place, 0)?;
        keep(&mut engine, &key, &bytes)?;
    }
    serve_kept(&mut engine)?;
    let index = crate::Index::reader(jsr_store::Reader::open(disk, engine.options.store())?)?;
    assert_eq!(code_rows(&engine)?.len(), 2);
    let list = index.rank_words("generated", None, crate::SearchOrder::Relevance, 10)?;
    assert_eq!(list.hits(0, 10)?.len(), 2);
    assert_eq!(index.code_walks.get(), 0);
    let mut question = [0.0; DIMENSIONS];
    question[0] = 1.0;
    assert_eq!(
        index
            .search_meaning_code(&question, MAKER, None, 10)?
            .0
            .len(),
        2
    );
    assert_eq!(index.code_walks.get(), 1);
    Ok(())
}

#[test]
fn search_scope_respects_nested_path_parts() -> Result<()> {
    let (disk, engine) = seed(2)?;
    let index = crate::Index::reader(jsr_store::Reader::open(disk, engine.options.store())?)?;
    let folder = index
        .folders
        .first()
        .ok_or_else(|| damage("fixture folder"))?;
    for (path, expected) in [
        ("", 2),
        ("00000000", 2),
        ("0000000", 0),
        ("00000000/00000001.txt", 1),
    ] {
        let filter = crate::SearchFilter {
            path: Some((folder.id, path.as_bytes().to_vec())),
            ..crate::SearchFilter::default()
        };
        let scope = index.search_scope(&filter, None)?;
        assert_eq!(
            scope.allowed.as_ref().map(std::collections::BTreeSet::len),
            Some(expected),
            "{path:?}"
        );
    }
    Ok(())
}

/// Store an actual prefix, then search the immutable committed index; a memory-only
/// meaning ledger test would not catch missing code rows or a parked engine prefix.
#[test]
fn a_committed_partial_book_is_findable_on_both_real_search_paths() -> Result<()> {
    struct Book(Vec<u8>);
    impl Source for Book {
        fn events(
            &self,
            _: &Folder,
            _: &Options,
        ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
            Ok(Box::new(std::iter::once(Ok(SourceEvent::File(
                SourceFile {
                    path: b"book.txt".to_vec(),
                    size: self.0.len() as u64,
                    mtime: 1,
                },
            )))))
        }
        fn open(&self, _: &Folder, _: &[u8]) -> std::io::Result<Input> {
            Ok(Input::Generated(self.0.clone()))
        }
    }
    let source = Book(
        (0..66)
            .map(|n| format!("section{n:02} ").repeat(200))
            .collect::<Vec<_>>()
            .join("\n")
            .into_bytes(),
    );
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut e = Engine::on_disk(disk.clone(), options.clone())?;
    let mut sink = std::io::sink();
    e.run(&[PathBuf::from(ROOT)], &source, &mut sink)?;
    let (place, row) = first_place(&e)?;
    let served = row.served.ok_or(damage("missing book"))?;
    let version = served.meaning_version()?;
    let reading = stored_answer(e.writer.reader(), &served.record)?;
    let mut groups = groups(reading.text()?);
    let first = groups.next().ok_or(damage("missing first group"))?;
    let last_served = first
        .passages
        .last()
        .ok_or(damage("empty group"))?
        .range
        .end;
    assert_eq!(first.passages.len(), jsr_meaning::GROUP_SIZE);
    assert!(groups.next().is_some(), "fixture must have a missing tail");
    let mut query = vec![0.0; DIMENSIONS];
    query[0] = 1.0;
    let vectors = Vectors {
        maker: MAKER,
        sources: first.sources,
        numbers: DIMENSIONS as u32,
        vectors: query.repeat(jsr_meaning::GROUP_SIZE),
        tokens: vec![2; jsr_meaning::GROUP_SIZE],
        notes: None,
    };
    let key = group_key(version.fingerprint, first.given)?;
    let bytes = vectors
        .encode(version.fingerprint)
        .map_err(|e| damage(e.0))?;
    let value = jsr_meaning::code::group_value(&key, vectors.vectors.as_chunks::<DIMENSIONS>().0)?;
    keep(&mut e, &key, &bytes)?;
    let mut durable = ledger(&mut e, &mut sink);
    assert!(durable.serve(
        &place,
        State {
            maker: MAKER.into(),
            cut: jsr_meaning::prefix_cut(),
            passages: jsr_meaning::GROUP_SIZE as u64,
            over_limit: 0,
            groups: vec![first.given],
        },
        &[value]
    )?);
    durable.commit()?;
    let ix = crate::Index::reader(Reader::open(disk, options.store())?)?;
    ix.check()?;
    let c = ix.summary.meaning_coverage();
    assert_eq!((c.served, c.partial, c.waiting()), (0, 1, 1));
    for hits in [
        ix.search_meaning(&query, MAKER, None, 1)?,
        ix.search_meaning_code(&query, MAKER, None, 1)?.0,
    ] {
        let [hit] = hits.as_slice() else {
            return Err(damage("a real committed prefix must be searchable"));
        };
        assert!(
            hit.passage
                .as_ref()
                .ok_or(damage("missing passage"))?
                .range
                .end
                <= last_served
        );
    }
    Ok(())
}
