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

/// A folder with one file of this name.
struct One(&'static str, Vec<u8>);
impl Source for One {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        Ok(Box::new(std::iter::once(Ok(SourceEvent::File(
            SourceFile {
                path: self.0.into(),
                size: self.1.len() as u64,
                mtime: 1,
            },
        )))))
    }
    fn open(&self, _: &Folder, _: &[u8]) -> std::io::Result<Input> {
        Ok(Input::Generated(self.1.clone()))
    }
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
        replaced: None,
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
    let source = One(
        "book.txt",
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

#[test]
fn by_meaning_too_a_mailbox_is_found_by_the_mails_of_the_days_asked_for() -> Result<()> {
    // As a mailbox is read: each mail with its subject, its sender and its day.
    let mail = |subject: &str, date: &str, word: &str| {
        let words = format!("{word} ").repeat(600);
        format!("{subject}\nFrom: Ada · {date}\n{words}\n")
    };
    let old = mail("Old", "2019-05-03", "alder");
    let new = mail("New", "2024-06-12", "birch");
    let map = |start: usize, mail: &str, n: usize, date: &str| {
        let (first, words) = ((n - 1) * 1000, 600);
        format!(
            "{start} {} {start} {} {} {} {n} {date} {first} {} {words}\n",
            start + mail.len() - 1,
            start + 3,
            start + 10,
            start + 13,
            first + 700
        )
    };
    let map = map(0, &old, 1, "2019-05-03") + &map(old.len(), &new, 2, "2024-06-12");
    let source = One("Box.mbox", format!("{old}{new}").into_bytes());
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut e = Engine::on_disk(disk.clone(), options.clone())?;
    e.run(&[PathBuf::from(ROOT)], &source, &mut std::io::sink())?;
    let (place, row) = first_place(&e)?;
    let served = row.served.ok_or(damage("missing mailbox"))?;
    // The reader of this folder makes plain text of it; its map of the mails comes with it here.
    let bytes = e.writer.reader().record(&served.record)?;
    let bytes = bytes.ok_or(damage("missing record"))?;
    let record = jsr_record::Record::read(&bytes, bytes.len(), None)?;
    let mut parts = record.parts;
    parts.push(jsr_record::Part {
        name: crate::messages::PART,
        bytes: map.as_bytes(),
    });
    parts.sort_by_key(|part| part.name);
    let read = jsr_record::Key {
        fingerprint: record
            .fingerprint
            .try_into()
            .map_err(|_| damage("fingerprint"))?,
        kind: record.kind,
        form: record.form,
        given: record.given,
        maker: b"mbox 14",
        bounds: record.bounds,
    };
    let read = jsr_record::encode(&read, &parts)?;
    let key = jsr_record::Record::read(&read, read.len(), None)?.key;
    keep(&mut e, key, &read)?;
    let (_, before) = first_place(&e)?;
    let mut with_mails = before.clone();
    decide::whole_version(
        &mut with_mails,
        served.fingerprint.clone(),
        key.into(),
        served.lengths,
    )?;
    e.put(&place, Some(&before), Some(&with_mails), None, None)?;
    e.commit(&mut std::io::sink())?;
    let served = with_mails.served.ok_or(damage("missing mailbox"))?;
    let version = served.meaning_version()?;
    let text = &format!("{old}{new}");
    let group = groups(text).next().ok_or(damage("missing group"))?;
    let second = text.find("birch").ok_or(damage("missing second mail"))?;
    // The mail of 2019 is what is asked for word by word, that of 2024 comes near it.
    let mut vectors = Vec::new();
    for passage in &group.passages {
        let middle = usize::midpoint(passage.range.start, passage.range.end);
        let near = usize::from(middle > second);
        let mut vector = vec![0.0; DIMENSIONS];
        vector[near] = 1.0;
        vectors.extend(vector);
    }
    let count = group.passages.len();
    assert!(count > 2, "each mail fills passages of its own");
    let key = group_key(version.fingerprint, group.given)?;
    let record = Vectors {
        maker: MAKER,
        sources: group.sources,
        numbers: DIMENSIONS as u32,
        vectors,
        tokens: vec![2; count],
        notes: None,
    };
    let bytes = record
        .encode(version.fingerprint)
        .map_err(|e| damage(e.0))?;
    keep(&mut e, &key, &bytes)?;
    serve_kept(&mut e)?;
    let index = crate::Index::reader(Reader::open(disk, options.store())?)?;
    let mut question = vec![0.0; DIMENSIONS];
    (question[0], question[1]) = (0.8, 0.6);
    let day = |days: i128| days * 86_400_000_000_000 + 43_200_000_000_000;
    let own = crate::OwnTime {
        first: day(18_019),
        last: day(19_886),
        alone: true,
    };
    let own = Arc::new(crate::OwnTimes::from([(place, own)]));
    let found = |from: Option<i128>, to: Option<i128>, exact| -> Result<Vec<String>> {
        let filter = crate::SearchFilter {
            changed_from: from,
            changed_to: to,
            own: Some(own.clone()),
            ..crate::SearchFilter::default()
        };
        let mails = filter.mails();
        let within = crate::Within {
            allowed: None,
            mails: mails.as_ref(),
        };
        let hits = index.search_meaning_filtered(&question, MAKER, "alder", 5, exact, within)?;
        // Which of the two mails is shown.
        let words = hits.0.iter().map(|hit| {
            let holds = |word| hit.lines.iter().any(|line| line.text.contains(word));
            format!("{} {}", holds("alder"), holds("birch"))
        });
        Ok(words.collect())
    };
    for exact in [true, false] {
        assert_eq!(found(None, None, exact)?, ["true false"]);
        let june = (Some(day(19_875)), Some(day(19_904)));
        assert_eq!(found(june.0, june.1, exact)?, ["false true"]);
        let between = found(Some(day(19_000)), Some(day(19_100)), exact)?;
        assert!(between.is_empty(), "no mail of those days: {between:?}");
    }
    Ok(())
}

fn earlier(engine: &mut Engine) -> Result<Vec<Vec<u8>>> {
    let (key, _) = first_place(engine)?;
    MeaningLedger {
        engine,
        out: &mut std::io::sink(),
        folders: Vec::new().into_iter(),
        page: None,
        turn: Turn::Listed,
        long: VecDeque::new(),
        summary_bytes: 0,
        replaced: None,
    }
    .earlier_groups(&key)
}

/// A file changes, by the hour or by the day: its vectors of before are found by the run that
/// read the change and by a later one, however often it changed since, until they are forgotten.
#[test]
fn the_vectors_from_before_a_change_are_found_until_they_are_forgotten() -> Result<()> {
    const DAY: i128 = 86_400_000_000_000;
    let disk = Arc::new(MemoryDisk::new());
    let read = |personal: bool, day: i128, text: &str| -> Result<Engine> {
        let options = Options {
            now: Some((20_000 + day) * DAY),
            ..Options::default()
        };
        let mut engine = Engine::on_disk(disk.clone(), options)?;
        engine.personal_form = personal;
        let source = One("mail.txt", text.as_bytes().to_vec());
        engine.run(&[PathBuf::from(ROOT)], &source, &mut std::io::sink())?;
        Ok(engine)
    };
    let mut engine = read(true, 0, "one")?;
    let (_, place) = first_place(&engine)?;
    let (_, before, bytes) = vector(&engine, &place, 0)?;
    keep(&mut engine, &before, &bytes)?;
    serve_kept(&mut engine)?;
    drop(engine);
    let found = std::slice::from_ref(&before);

    let mut engine = read(true, 0, "one two")?;
    assert_eq!(earlier(&mut engine)?, found, "in the same run");
    drop(engine);
    // Of another length each time: a file of the same size and time is not read again.
    let longer = |n: usize| format!("one two{}", " more".repeat(n));
    for n in 1..=6 {
        let mut engine = read(true, 1, &longer(n))?;
        assert_eq!(engine.readers_run, 1);
        assert_eq!(earlier(&mut engine)?, found, "change {n}");
    }
    let mut engine = read(true, 1, &longer(6))?;
    assert!(engine.replaced.is_empty());
    assert_eq!(earlier(&mut engine)?, found, "nothing changed since");
    drop(engine);

    let mut engine = read(true, 9, &longer(6))?;
    assert_eq!(earlier(&mut engine)?, Vec::<Vec<u8>>::new(), "forgotten");
    Ok(())
}

/// An index of the person's own making keeps no notes; the run that reads the change knows.
#[test]
fn an_index_without_notes_finds_the_vectors_of_this_run_s_changes() -> Result<()> {
    let mut engine = Engine::on_disk(Arc::new(MemoryDisk::new()), Options::default())?;
    let read = |engine: &mut Engine, text: &str| {
        let source = One("mail.txt", text.as_bytes().to_vec());
        engine.run(&[PathBuf::from(ROOT)], &source, &mut std::io::sink())
    };
    read(&mut engine, "one")?;
    let (_, place) = first_place(&engine)?;
    let (_, before, bytes) = vector(&engine, &place, 0)?;
    keep(&mut engine, &before, &bytes)?;
    serve_kept(&mut engine)?;
    read(&mut engine, "one two")?;
    assert_eq!(earlier(&mut engine)?, [before]);
    Ok(())
}
