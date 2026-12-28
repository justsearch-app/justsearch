//! The document bytes and saved groups survive while the *place* carrying them changes.
use super::*;

struct Names<'a> {
    names: &'a [&'a str],
    body: &'a [u8],
}

impl Source for Names<'_> {
    // A personal folder observed as empty is distinct from an unavailable root.
    fn personal_listing(&self) -> bool {
        true
    }
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        Ok(Box::new(self.names.iter().map(|name| {
            Ok(SourceEvent::File(SourceFile {
                path: name.as_bytes().to_vec(),
                mtime: 1,
                size: self.body.len() as u64,
            }))
        })))
    }
    fn open(&self, _: &Folder, _: &[u8]) -> std::io::Result<Input> {
        Ok(Input::Generated(self.body.to_vec()))
    }
}

fn scan(engine: &mut Engine, names: &[&str], body: &[u8]) -> Result<()> {
    engine.slice = None;
    engine.run(
        &[PathBuf::from("books")],
        &Names { names, body },
        &mut std::io::sink(),
    )?;
    Ok(())
}

fn ledger<'a>(engine: &'a mut Engine, out: &'a mut dyn Write) -> Result<MeaningLedger<'a>> {
    let rows = folders(engine.writer.reader())?;
    Ok(MeaningLedger {
        engine,
        out,
        folders: rows.into_iter(),
        page: None,
        turn: Turn::Listed,
        long: VecDeque::new(),
        summary_bytes: 0,
        replaced: None,
    })
}

// A real saved beginning and a later retained group which must *not* be served across the gap.
fn prepare(engine: &mut Engine, name: &str) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let (key, raw) = engine
        .writer
        .reader()
        .range(Some(b"p"), Some(b"q"), 10)?
        .into_iter()
        .find(|(k, _)| k.ends_with(name.as_bytes()))
        .ok_or(damage("missing fixture"))?;
    let served = Place::decode(&raw)?.served.ok_or(damage("no saved text"))?;
    let version = served.meaning_version()?;
    let text = stored_answer(engine.writer.reader(), &version.record)?;
    let parts = groups(text.text()?).collect::<Vec<_>>();
    assert_eq!(parts.len(), 3);
    let first = fixture_vector(&version, &parts[0])?;
    let second = fixture_vector(&version, &parts[1])?;
    let later = fixture_vector(&version, &parts[2])?;
    let mut sink = std::io::sink();
    let mut ledger = ledger(engine, &mut sink)?;
    ledger.keep(&first.0, first.1)?;
    ledger.keep(&later.0, later.1)?;
    assert!(ledger.serve_prefix(
        &key,
        State {
            maker: MAKER.into(),
            cut: jsr_meaning::prefix_cut(),
            passages: jsr_meaning::GROUP_SIZE as u64,
            over_limit: 0,
            groups: vec![parts[0].given]
        },
        &[first.2],
        parts[1].given
    )?);
    ledger.commit()?;
    Ok((key, first.0, second.1))
}

#[test]
fn a_light_pass_recovers_a_moved_book() -> Result<()> {
    journey("move", &[&["renamed.txt"]], "renamed.txt")
}
#[test]
fn a_light_pass_recovers_a_copied_book() -> Result<()> {
    journey("copy", &[&["book.txt", "copy.txt"]], "copy.txt")
}
#[test]
fn a_light_pass_recovers_a_returned_book() -> Result<()> {
    journey("return", &[&[], &["book.txt"]], "book.txt")
}

fn journey(journey: &str, steps: &[&[&str]], target: &str) -> Result<()> {
    let source = Books::new(1, jsr_meaning::GROUP_SIZE * 2 + 3);
    let size = jsr_meaning::GROUP_SIZE as u64;
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    scan(&mut engine, &["book.txt"], &source.body)?;
    let (_, group, missing) = prepare(&mut engine, "book.txt")?;
    for names in steps {
        scan(&mut engine, names, &source.body)?;
    }
    drop(engine);
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let (place, raw) = engine
        .writer
        .reader()
        .range(Some(b"p"), Some(b"q"), 10)?
        .into_iter()
        .find(|(k, _)| k.ends_with(target.as_bytes()))
        .ok_or(damage("missing new place"))?;
    let start = Place::decode(&raw)?.served.ok_or(damage("not served"))?;
    assert!(
        start.meaning.is_none(),
        "{journey}: expected a new place without any published groups"
    );
    assert!(
        engine.writer.reader().record(&group)?.is_some(),
        "{journey}: vector no longer retained"
    );
    let (report, reads) = light_meaning(&mut engine, 1, true)?;
    assert_eq!(
        (reads, report.runner_starts, report.groups_made),
        (1, 0, 0),
        "{journey}: recovery must use only stored groups"
    );
    let raw = engine
        .writer
        .reader()
        .get(&place)?
        .ok_or(damage("missing recovered place"))?;
    let state = Place::decode(&raw)?.served.and_then(|s| s.meaning);
    assert!(
        state
            .as_ref()
            .is_some_and(|s| s.prefix() && s.passages == size && s.groups.len() == 1),
        "{journey}: light pass did not publish precisely the contiguous beginning: {state:?}"
    );
    let witness = crate::meaning::continuation_key(&place);
    assert!(
        engine.writer.reader().get(&witness)?.is_some(),
        "{journey}: missing next-group witness"
    );
    drop(engine);
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    let number = engine.writer.commit_number();
    assert_eq!(
        light_meaning(&mut engine, 2, true)?.1,
        0,
        "{journey}: reopened unchanged text"
    );
    assert_eq!(engine.writer.commit_number(), number);
    engine.keep_record(&missing)?;
    engine.commit(&mut std::io::sink())?;
    let (finished, reads) = light_meaning(&mut engine, 3, true)?;
    let expected = 1 + u64::from(journey == "copy");
    assert_eq!(
        (finished.coverage.served, reads),
        (expected, expected),
        "{journey}: restored exact gap"
    );
    assert!(engine.writer.reader().get(&witness)?.is_none());
    crate::Index::reader(Reader::open(disk, options.store())?)?.check()?;
    Ok(())
}

// A retained later group alone must not produce meaning for the unprepared beginning.
#[test]
fn a_gap_at_zero_has_no_prefix_or_citation() -> Result<()> {
    let source = Books::new(1, jsr_meaning::GROUP_SIZE * 2 + 3);
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    scan(&mut engine, &["book.txt"], &source.body)?;
    let (place, raw) = engine
        .writer
        .reader()
        .range(Some(b"p"), Some(b"q"), 1)?
        .pop()
        .ok_or(damage("no book"))?;
    let served = Place::decode(&raw)?.served.ok_or(damage("no book text"))?;
    let version = served.meaning_version()?;
    let text = stored_answer(engine.writer.reader(), &version.record)?;
    let later = groups(text.text()?)
        .nth(2)
        .ok_or(damage("no later group"))?;
    let (_, bytes, _) = fixture_vector(&version, &later)?;
    engine.keep_record(&bytes)?;
    engine.commit(&mut std::io::sink())?;
    let (report, reads) = light_meaning(&mut engine, 1, true)?;
    assert_eq!(reads, 1);
    assert_eq!(
        (
            report.coverage.partial,
            report.coverage.served,
            report.coverage.passages
        ),
        (0, 0, 0)
    );
    assert_eq!(engine.writer.reader().get(&place)?, Some(raw));
    assert!(
        engine
            .writer
            .reader()
            .get(&crate::meaning::continuation_key(&place))?
            .is_none()
    );
    crate::Index::reader(Reader::open(disk, options.store())?)?.check()?;
    Ok(())
}

struct Unavailable<'a>(&'a std::cell::Cell<usize>);
impl jsr_meaning::Start for Unavailable<'_> {
    type Runner = jsr_meaning::VectorRunner;
    fn start(
        &mut self,
        _: u32,
    ) -> std::result::Result<(Self::Runner, Vec<u8>), jsr_meaning::LaunchError> {
        self.0.set(self.0.get() + 1);
        Err(jsr_meaning::LaunchError {
            started: false,
            reason: "fixture runtime is unavailable".into(),
            closing: jsr_meaning::Closing::Clean,
        })
    }
}

#[test]
fn a_proved_gap_checks_the_failed_real_ledger_start_before_opening_text() -> Result<()> {
    let source = Books::new(1, jsr_meaning::GROUP_SIZE * 2 + 3);
    let disk = Arc::new(MemoryDisk::new());
    let options = Options::default();
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    scan(&mut engine, &["book.txt"], &source.body)?;
    let (place, _, _) = prepare(&mut engine, "book.txt")?;
    let witness = crate::meaning::continuation_key(&place);
    let saved = engine
        .writer
        .reader()
        .get(&place)?
        .ok_or(damage("missing original place"))?;
    let next = engine
        .writer
        .reader()
        .get(&witness)?
        .ok_or(damage("missing original witness"))?;
    drop(engine);
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    engine.slice = Some(Slice::new(
        crate::RunBounds::default(),
        false,
        1,
        Instant::now(),
        BTreeMap::new(),
        || false,
        |_| Ok(()),
    )?);
    let attempts = std::cell::Cell::new(0);
    let mut model = jsr_meaning::Session::new(Unavailable(&attempts), 1, &[]);
    let mut sink = std::io::sink();
    let mut ledger = ledger(&mut engine, &mut sink)?;
    MEANING_TEXT_READS.set(0);
    let report =
        jsr_meaning::run(&mut ledger, Some(&mut model)).map_err(crate::meaning::engine_error)?;
    assert_eq!(attempts.get(), 1, "no failing model attempt");
    assert_eq!(
        MEANING_TEXT_READS.get(),
        0,
        "tried to read a book before discovering its model was unavailable"
    );
    assert_eq!(report.coverage.partial, 1);
    assert_eq!(engine.writer.reader().get(&place)?, Some(saved));
    assert_eq!(engine.writer.reader().get(&witness)?, Some(next));
    crate::Index::reader(Reader::open(disk, options.store())?)?.check()?;
    Ok(())
}
