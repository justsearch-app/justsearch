//! The stage against an in-memory ledger, a scripted drawer and a scripted runner: no store,
//! no helper or model process, no model file. Cases and their planted faults: tests/CASES.md;
//! the cases of a larger suite held here: tests/COVERAGE.md.
use crate::{
    Bounds as Program, Coverage, Drawer, Ledger, Opened, Options, Pages, Place, Recognizer,
    Records, Session, StageError, check,
    decide::{
        self, Attempts, Entry, NOT_SUPPLIED, Outcome, Request, WAITING, attempt_key,
        drawing_bounds, drawn_choice, drawn_pixels, pixel_hash, recognized_bytes, record_bytes,
        text, waiting_reason,
    },
    drawing::{Page, Pixels, Refused},
    recognize,
    runner::{Line, PageResult},
    scan_model,
    stage::{catalog, stored},
};
use jsr_record::{Bounds, Composed, Drawing, Drawn, Recognition, Record};
use sha2::{Digest, Sha256};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

type Result<T> = std::result::Result<T, StageError<String>>;

/// What the scripted drawer, runner and ledger saw, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Open,
    Draw(u64),
    Cheap(u8),
    Spawn,
    Start,
    Recognize(u8),
    Finish,
    Commit {
        drawn: usize,
        recognized: usize,
        served: bool,
    },
}
type Log = Rc<RefCell<Vec<Event>>>;
fn count(log: &Log, f: impl Fn(&Event) -> bool) -> usize {
    log.borrow().iter().filter(|e| f(e)).count()
}

const FP: [u8; 32] = [7; 32];
fn program() -> Program {
    Program {
        file_bytes: 104_857_600,
        chars: 10_485_760,
        memory_bytes: 536_870_912,
        ms: 60_000,
        pixels: 50_000_000,
    }
}
/// Models and runtime given (the scripted runner opens neither).
pub(crate) fn options() -> Options {
    Options {
        bounds: program(),
        models: Some("models".into()),
        runtime: Some("runtime".into()),
        runner: None,
        threads: 1,
        helper: Vec::new(),
        max_item_bytes: 1 << 26,
        upkeep_bytes: 1 << 30,
        route: crate::Route::Heavy,
        cheap: None,
        default: false,
        second: false,
    }
}
fn bare() -> Options {
    Options {
        models: None,
        runtime: None,
        ..options()
    }
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn reader_maker(kind: &str) -> &'static str {
    if kind == "pdf" { "pdf 3" } else { "picture 1" }
}
fn reader_bytes(kind: &str, parts: BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    reader_bytes_with(kind, &program().key(), parts)
}
fn reader_bytes_with(kind: &str, bounds: &str, parts: BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    record_bytes(FP, "text", b"", reader_maker(kind), bounds, &parts).unwrap()
}
fn key_of(bytes: &[u8]) -> Vec<u8> {
    Record::read(bytes, bytes.len(), None).unwrap().key.to_vec()
}
fn line(text: &str) -> Line {
    Line {
        text: text.into(),
        corners: [[0., 0.]; 4],
        confidence: 1.,
    }
}
fn pixels(fill: u8) -> Pixels {
    Pixels {
        width: 8,
        height: 8,
        gray: vec![fill; 64],
        notes: String::new(),
    }
}

/// A refusal of the checked opening.
type Refusal = fn() -> Opened<std::convert::Infallible>;
/// An index of one place, in memory: what the last commit holds and what is staged.
struct Mem {
    kept: BTreeMap<Vec<u8>, Vec<u8>>,
    staged: BTreeMap<Vec<u8>, Vec<u8>>,
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    staged_rows: BTreeMap<Vec<u8>, Vec<u8>>,
    staged_bytes: usize,
    budget: usize,
    kind: String,
    reader: Vec<u8>,
    served: Option<Vec<u8>>,
    /// A new text went into the word batch since the last commit: as in the index, the batch
    /// takes one a place.
    batched: bool,
    outcome: String,
    coverage: Coverage,
    covers: Vec<Coverage>,
    waits: usize,
    /// How opening the file goes; read within the bound unless set.
    opening: Option<Refusal>,
    log: Log,
    /// What each commit published: the event log's length then, the served record, the
    /// coverage.
    published: Vec<(usize, Option<Vec<u8>>, Coverage)>,
}
impl Mem {
    fn new(kind: &str, pages: &[&str], log: &Log) -> Self {
        let list: String = pages.iter().map(|p| format!("{p}\n")).collect();
        Self::with_reader(
            kind,
            reader_bytes(
                kind,
                BTreeMap::from([
                    ("outcome".into(), b"no-text".to_vec()),
                    ("to-recognize".into(), list.into_bytes()),
                ]),
            ),
            log,
        )
    }
    fn with_reader(kind: &str, reader: Vec<u8>, log: &Log) -> Self {
        let key = key_of(&reader);
        Self {
            kept: BTreeMap::from([(key.clone(), reader)]),
            staged: BTreeMap::new(),
            rows: BTreeMap::new(),
            staged_rows: BTreeMap::new(),
            staged_bytes: 0,
            budget: usize::MAX,
            kind: kind.into(),
            reader: key,
            served: None,
            batched: false,
            outcome: "no-text".into(),
            coverage: Coverage::default(),
            covers: Vec::new(),
            waits: 0,
            opening: None,
            log: log.clone(),
            published: Vec::new(),
        }
    }
    fn add(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        let key = key_of(&bytes);
        self.kept.insert(key.clone(), bytes);
        key
    }
    fn of_kind(&self, kind: &str) -> Vec<Vec<u8>> {
        self.kept
            .values()
            .filter(|b| Record::read(b, b.len(), None).unwrap().kind == kind)
            .cloned()
            .collect()
    }
    fn served_bytes(&self) -> Vec<u8> {
        self.kept[self.served.as_ref().expect("a served record")].clone()
    }
    fn served_text(&self) -> String {
        let bytes = self.served_bytes();
        let r = Record::read(&bytes, bytes.len(), None).unwrap();
        text(&r, "text").unwrap().to_owned()
    }
    fn row(&self, key: &[u8]) -> Attempts {
        Attempts::decode(self.rows.get(key).map(Vec::as_slice)).unwrap()
    }
    fn catalog(&self) -> Vec<Entry> {
        catalog(self, &FP).unwrap()
    }
    /// Compose under `program` and serve for `model`, as a finished run would.
    fn compose_and_serve(&mut self, pages: &[&str], drawing: &str, model: &str, program: &Program) {
        let reader = self.kept[&self.reader].clone();
        let bytes = compose_for(self, &reader, pages, drawing, model, program);
        let key = self.add(bytes.clone());
        let coverage = Coverage {
            requested: BTreeMap::from([(model.to_owned(), pages.len() as u64)]),
            served: BTreeMap::from([(model.to_owned(), pages.len() as u64)]),
            ..Coverage::default()
        };
        self.serve(&key, &bytes, &coverage).unwrap();
        self.commit().unwrap();
    }
}
impl Records for Mem {
    type Error = String;
    fn keys(&self, fp: &[u8]) -> std::result::Result<Vec<Vec<u8>>, String> {
        let mut keys: Vec<_> = self
            .kept
            .keys()
            .filter(|k| k.starts_with(fp))
            .cloned()
            .collect();
        let staged: Vec<_> = self
            .staged
            .keys()
            .filter(|k| k.starts_with(fp) && !keys.contains(k))
            .cloned()
            .collect();
        keys.extend(staged);
        Ok(keys)
    }
    fn bytes(&self, key: &[u8]) -> std::result::Result<Option<Vec<u8>>, String> {
        Ok(self.staged.get(key).or(self.kept.get(key)).cloned())
    }
}
impl Ledger for Mem {
    type File = ();
    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> std::result::Result<(), String> {
        assert!(!self.kept.contains_key(key) && !self.staged.contains_key(key));
        self.staged_bytes += bytes.len();
        self.staged.insert(key.to_vec(), bytes);
        Ok(())
    }
    fn attempts(&self, key: &[u8]) -> std::result::Result<Option<Vec<u8>>, String> {
        Ok(self.rows.get(key).cloned())
    }
    fn count(&mut self, key: &[u8], value: &[u8]) -> std::result::Result<(), String> {
        self.staged_rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn cover(&mut self, coverage: &Coverage) -> std::result::Result<(), String> {
        self.coverage = coverage.clone();
        self.covers.push(coverage.clone());
        Ok(())
    }
    fn serve(
        &mut self,
        key: &[u8],
        record: &[u8],
        coverage: &Coverage,
    ) -> std::result::Result<(), String> {
        let r = Record::read(record, record.len(), Some(key)).map_err(|e| e.to_string())?;
        self.outcome = text(&r, "outcome").map_err(|e| e.to_string())?.into();
        if self.served.as_deref() != Some(key) && std::mem::replace(&mut self.batched, true) {
            return Err("duplicate document identity".into());
        }
        self.served = Some(key.to_vec());
        self.coverage = coverage.clone();
        Ok(())
    }
    fn wait(&mut self) -> std::result::Result<(), String> {
        self.outcome = "waiting".into();
        self.waits += 1;
        Ok(())
    }
    fn open<D>(
        &mut self,
        read: impl FnOnce(()) -> crate::Result<Option<D>>,
    ) -> std::result::Result<Opened<D>, StageError<String>> {
        if let Some(opening) = self.opening {
            self.log.borrow_mut().push(Event::Open);
            return Ok(match opening() {
                Opened::File(never) => match never {},
                Opened::Unavailable => Opened::Unavailable,
                Opened::ChangedBefore => Opened::ChangedBefore,
                Opened::ChangedDuring => Opened::ChangedDuring,
                Opened::OverFileBound => Opened::OverFileBound,
            });
        }
        Ok(match read(())? {
            Some(d) => Opened::File(d),
            None => Opened::OverFileBound,
        })
    }
    fn full(&self) -> bool {
        self.staged_bytes >= self.budget
    }
    fn commit(&mut self) -> std::result::Result<(), String> {
        self.kept.append(&mut self.staged);
        self.rows.append(&mut self.staged_rows);
        self.staged_bytes = 0;
        self.batched = false;
        let event = Event::Commit {
            drawn: self.of_kind("drawn").len(),
            recognized: self.of_kind("recognized").len(),
            served: self.served.is_some(),
        };
        self.log.borrow_mut().push(event);
        let at = self.log.borrow().len();
        self.published
            .push((at, self.served.clone(), self.coverage.clone()));
        Ok(())
    }
}

/// What the scripted drawing helper answers for a page.
#[derive(Clone, Copy)]
enum Draw {
    /// 8 by 8 pixels of this byte, with these notes.
    Pixels(u8, &'static str),
    /// Pixels of this byte after so many seconds.
    Slow(u8, u64),
    Over,
}
struct Script {
    /// The seconds it may take for a page, and those the helper was begun with.
    time: u64,
    begun: u64,
    pages: Vec<Draw>,
    log: Log,
}
impl Script {
    fn new(pages: &[Draw], log: &Log) -> Self {
        Self {
            time: 60,
            begun: 0,
            pages: pages.to_vec(),
            log: log.clone(),
        }
    }
}
impl Drawer<()> for Script {
    type Pages = Script;
    fn open(&self, (): (), _: [u8; 32], _: &str) -> crate::Result<Option<Script>> {
        self.log.borrow_mut().push(Event::Open);
        Ok(Some(Script::new(&self.pages, &self.log)))
    }
}
impl Pages for Script {
    fn start(&mut self) -> crate::Result<std::result::Result<(), Refused>> {
        if self.begun == 0 {
            self.begun = self.time;
        }
        Ok(Ok(()))
    }
    fn allow(&mut self, time: std::time::Duration) {
        self.time = time.as_secs();
    }
    fn page(&mut self, number: u64) -> crate::Result<Page> {
        self.log.borrow_mut().push(Event::Draw(number));
        Ok(match self.pages[number as usize - 1] {
            Draw::Pixels(fill, notes) => Page::Pixels(Pixels {
                notes: notes.into(),
                ..pixels(fill)
            }),
            Draw::Slow(fill, needs) if self.begun >= needs => Page::Pixels(pixels(fill)),
            Draw::Slow(..) => Page::Timeout,
            Draw::Over => Page::OverPixels,
        })
    }
}

/// How the scripted runner answers: lines `word<byte>` for a page of that byte (no lines for
/// a white page, 255); always a death; always a time-out; its second exchange rejects the
/// first answer (an extra frame) and dies; an extra frame at the closing rejects the last
/// answer; this text for every page; two columns on every page; a time-out for pages above a byte;
/// or no runner at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Normal,
    Die,
    Hang,
    Next,
    Tail,
    Text(&'static str),
    Columns,
    HangAbove(u8),
    /// Every page needs so many seconds of the processor.
    Needs(u64),
    /// The person stops while a page is read.
    Stopped,
    /// The program will not end after its last answer.
    Stuck,
    /// The computer has no memory left for the page.
    NoMemory,
    Unavailable,
}
struct Runner {
    mode: Mode,
    log: Log,
    running: bool,
    exchanges: usize,
    rejected: bool,
    work: std::time::Duration,
}
impl Runner {
    fn up(&mut self) {
        if !self.running {
            self.log.borrow_mut().push(Event::Start);
            self.running = true;
            self.exchanges = 0;
            self.rejected = false;
        }
    }
}
impl Recognizer for Runner {
    fn prepare(&mut self) -> std::result::Result<Option<PageResult>, String> {
        self.up();
        Ok(None)
    }
    fn recognize(
        &mut self,
        _: u32,
        _: u32,
        gray: &[u8],
    ) -> std::result::Result<PageResult, String> {
        self.up();
        self.log.borrow_mut().push(Event::Recognize(gray[0]));
        if self.mode == Mode::NoMemory {
            return Err("cannot allocate runner answer".into());
        }
        self.exchanges += 1;
        let result = match self.mode {
            Mode::Die => PageResult::Died,
            Mode::Hang => PageResult::Timeout,
            Mode::Next if self.exchanges == 2 => {
                self.rejected = true;
                PageResult::Died
            }
            Mode::HangAbove(n) if gray[0] > n => PageResult::Timeout,
            Mode::Needs(n) if self.work.as_secs() < n => PageResult::Timeout,
            Mode::Stopped => PageResult::Stopped,
            Mode::Text(text) => PageResult::Lines(vec![line(text)]),
            Mode::Columns => PageResult::Lines(columns()),
            _ if gray[0] == 255 => PageResult::Lines(Vec::new()),
            _ => PageResult::Lines(vec![line(&format!("word{}", gray[0]))]),
        };
        if !matches!(result, PageResult::Lines(_)) {
            self.running = false;
        }
        Ok(result)
    }
    fn allow(&mut self, work: std::time::Duration) {
        self.work = work;
    }
    fn previous_answer_failed(&self) -> bool {
        self.rejected
    }
    fn finish(&mut self) -> std::result::Result<bool, String> {
        self.log.borrow_mut().push(Event::Finish);
        self.running = false;
        if self.mode == Mode::Stuck {
            return Err("was not reaped".into());
        }
        Ok(self.mode != Mode::Tail)
    }
    fn close(&mut self) -> std::result::Result<(), String> {
        self.running = false;
        Ok(())
    }
}
/// Four rows of two columns, the first ending in a broken word.
fn columns() -> Vec<Line> {
    let said = [
        "first", "ment", "second", "fifth", "third", "sixth", "agree-", "seventh",
    ];
    let place = |i: usize| (300. * (i % 2) as f32, 30. * (i / 2) as f32);
    let one = |(i, text): (usize, &str)| {
        let (x, y) = place(i);
        Line {
            text: text.into(),
            corners: [[x, y], [x + 250., y], [x + 250., y + 20.], [x, y + 20.]],
            confidence: 1.,
        }
    };
    said.into_iter().enumerate().map(one).collect()
}
fn session(mode: Mode, log: &Log) -> Session<Runner> {
    let log = log.clone();
    Session::new(Box::new(move || {
        log.borrow_mut().push(Event::Spawn);
        if mode == Mode::Unavailable {
            return Ok(Err("runtime runtime: not a loadable library".into()));
        }
        Ok(Ok(Runner {
            mode,
            log: log.clone(),
            running: false,
            exchanges: 0,
            rejected: false,
            work: Default::default(),
        }))
    }))
}
/// One run over the place: the stage, then the runner closed and the last commit.
fn run(mem: &mut Mem, drawer: &Script, mode: Mode, options: &Options) -> Result<()> {
    let mut session = session(mode, &mem.log);
    let (kind, reader, served, outcome, coverage) = (
        mem.kind.clone(),
        mem.reader.clone(),
        mem.served.clone(),
        mem.outcome.clone(),
        mem.coverage.clone(),
    );
    let place = Place {
        kind: &kind,
        reader: &reader,
        served: served.as_deref(),
        outcome: &outcome,
        coverage: &coverage,
    };
    recognize(mem, &place, &mut session, drawer, options)?;
    session.close()?;
    mem.commit().map_err(StageError::Ledger)
}
fn recognitions(log: &Log) -> Vec<u8> {
    log.borrow()
        .iter()
        .filter_map(|e| match e {
            Event::Recognize(b) => Some(*b),
            _ => None,
        })
        .collect()
}
fn reset(kind: &str, options: &Options) -> String {
    let b = &options.bounds;
    format!(
        "{};{};{};{};ms={};pixels={}",
        b.key(),
        reader_maker(kind),
        scan_model::drawing(kind),
        scan_model::maker(),
        b.ms,
        b.pixels
    )
}
fn recognize_attempt(kind: &str, fill: u8, options: &Options) -> Vec<u8> {
    attempt_key(
        &FP,
        b"recognize",
        &pixel_hash(&pixels(fill)),
        &scan_model::maker(),
        &reset(kind, options),
    )
}

// The eight cases of tests/CASES.md.

#[test]
fn a_composition_the_store_cannot_hold_leaves_the_reader_s_text() -> Result<()> {
    let log = Log::default();
    let reader = reader_bytes(
        "picture",
        BTreeMap::from([
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), "cover\n".repeat(1000).into_bytes()),
            ("marks".into(), b"6000 page 1\n".to_vec()),
            ("to-recognize".into(), b"1\n".to_vec()),
        ]),
    );
    let mut mem = Mem::with_reader("picture", reader, &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    let small = Options {
        max_item_bytes: 4096,
        ..options()
    };
    run(&mut mem, &drawer, Mode::Normal, &small)?;
    assert_eq!(mem.of_kind("recognized").len(), 1);
    assert!(mem.of_kind("composed").is_empty());
    assert!(mem.served.is_none());
    // The same pages under the usual bound: composed from what is kept.
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_eq!(recognitions(&log), [1]);
    assert!(mem.served_text().ends_with("cover\nword1\n"));
    Ok(())
}

/// C1: a page drawn and recognised and the file composed and served; nothing again after.
#[test]
fn a_page_is_drawn_recognised_composed_and_served() -> Result<()> {
    let log = Log::default();
    let reader = reader_bytes(
        "picture",
        BTreeMap::from([
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), b"cover\n".to_vec()),
            ("marks".into(), b"6 page 1\n6 page 2\n".to_vec()),
            ("to-recognize".into(), b"1\n2\n".to_vec()),
        ]),
    );
    let mut mem = Mem::with_reader("picture", reader, &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_eq!(recognitions(&log), [1, 2]);
    assert_eq!(mem.of_kind("drawn").len(), 2);
    assert_eq!(mem.of_kind("recognized").len(), 2);
    let served = mem.served_bytes();
    let r = Record::read(&served, served.len(), None)?;
    assert_eq!(
        Composed::parse(r.maker),
        Some(Composed::new(
            "picture 1",
            "pictures 1",
            &scan_model::maker()
        ))
    );
    assert_eq!(r.kind, "composed");
    assert_eq!(mem.served_text(), "cover\nword1\nword2\n");
    assert_eq!(text(&r, "marks")?, "6 page 1\n12 page 2\n");
    assert_eq!(text(&r, "outcome")?, "full");
    let model = BTreeMap::from([(scan_model::maker(), 2)]);
    assert_eq!(
        mem.coverage,
        Coverage {
            recognized: 2,
            requested: model.clone(),
            served: model,
            ..Coverage::default()
        }
    );
    // Nothing changed: no drawing, no recognition, nothing kept or written.
    let events = log.borrow().len();
    let kept = mem.kept.clone();
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_eq!(
        log.borrow()[events..],
        [Event::Commit {
            drawn: 2,
            recognized: 2,
            served: true
        }]
    );
    assert_eq!(mem.kept, kept);
    Ok(())
}

/// C2: the first death is counted, the second kept as `died`, and that serves after.
#[test]
fn two_deaths_keep_died() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    let attempt = recognize_attempt("picture", 1, &options());
    run(&mut mem, &drawer, Mode::Die, &options())?;
    assert!(mem.of_kind("recognized").is_empty(), "first death kept");
    assert_eq!(
        mem.row(&attempt),
        Attempts {
            deaths: 1,
            timeouts: 0
        }
    );
    assert_eq!(mem.coverage.waiting, 1);
    assert_eq!(
        mem.coverage.reasons,
        BTreeMap::from([("recognition runner died".into(), 1)])
    );
    assert!(mem.served.is_none());
    run(&mut mem, &drawer, Mode::Die, &options())?;
    let died = mem.of_kind("recognized");
    assert_eq!(died.len(), 1);
    let r = Record::read(&died[0], died[0].len(), None)?;
    assert_eq!(r.recognized().unwrap().unwrap().outcome, Recognition::Died);
    assert_eq!(
        mem.row(&attempt),
        Attempts {
            deaths: 2,
            timeouts: 0
        }
    );
    assert_eq!(mem.coverage.failed, 1);
    assert!(
        text(
            &Record::read(&mem.served_bytes(), mem.served_bytes().len(), None)?,
            "notes"
        )?
        .contains("page 1: recognition died")
    );
    run(&mut mem, &drawer, Mode::Die, &options())?;
    assert_eq!(recognitions(&log), [1, 1], "kept died recognised again");
    Ok(())
}

/// C3: each run tries a timing-out page once; three time-outs stop it, with nothing kept,
/// until a changed request (the reset text) starts its count again.
#[test]
fn three_timeouts_stop_until_a_reset() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    let mut options = options();
    for _ in 0..4 {
        run(&mut mem, &drawer, Mode::Hang, &options)?;
    }
    assert_eq!(recognitions(&log), [1, 1, 1]);
    assert!(
        mem.of_kind("recognized").is_empty(),
        "a time-out became a record"
    );
    assert_eq!(
        mem.row(&recognize_attempt("picture", 1, &options)),
        Attempts {
            deaths: 0,
            timeouts: 3
        }
    );
    assert_eq!((mem.coverage.failed, mem.coverage.waiting), (1, 0));
    assert_eq!(
        mem.coverage.reasons,
        BTreeMap::from([("recognition time-out limit".into(), 1)])
    );
    options.bounds.ms -= 1;
    run(&mut mem, &drawer, Mode::Hang, &options)?;
    assert_eq!(
        recognitions(&log),
        [1, 1, 1, 1],
        "a reset did not start again"
    );
    Ok(())
}

/// C4: the same pixels on two pages are recognised once: the waiting answer is settled
/// before the second page uses it, and the next page's exchange starts a fresh runner.
#[test]
fn the_same_pixels_on_two_pages_are_recognised_once() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2", "3"], &log);
    let drawer = Script::new(
        &[
            Draw::Pixels(1, ""),
            Draw::Pixels(1, ""),
            Draw::Pixels(2, ""),
        ],
        &log,
    );
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_eq!(recognitions(&log), [1, 2]);
    assert_eq!(mem.of_kind("drawn").len(), 3);
    assert_eq!(mem.of_kind("recognized").len(), 2);
    assert_eq!(mem.served_text(), "word1\nword1\nword2\n");
    assert_eq!(
        mem.covers[1].recognized, 2,
        "reuse before the answer was settled"
    );
    assert_eq!(count(&log, |e| *e == Event::Start), 2);
    Ok(())
}

/// C5: an answer is final only once the next exchange or the closing confirms it. An answer
/// rejected by the next exchange (`Next`) or the closing (`Tail`) is not kept and counts one
/// death against its own pixels; a fitted drawing under other bounds is drawn afresh.
#[test]
fn an_answer_is_kept_only_once_the_next_exchange_or_the_closing_confirms_it() -> Result<()> {
    for (mode, fitted) in [
        (Mode::Tail, false),
        (Mode::Next, false),
        (Mode::Normal, false),
        (Mode::Normal, true),
    ] {
        let clean = mode == Mode::Normal;
        let log = Log::default();
        let mut mem = Mem::new("pdf", &["1", "2"], &log);
        let mut options = options();
        let notes = if fitted { "dpi 150" } else { "" };
        let mut pages = vec![Draw::Pixels(1, notes), Draw::Pixels(2, notes)];
        if mode == Mode::Tail {
            pages[1] = Draw::Over;
        }
        if fitted {
            // A retained fitted drawing can predate this model. Drawing under a
            // lowered ceiling can change its pixels without changing its maker.
            options.bounds.pixels = 128;
            for page in ["1", "2"] {
                mem.add(
                    Drawn {
                        page: page.into(),
                        maker: "render 2".into(),
                        bounds: drawing_bounds(&options.bounds),
                        drawing: Drawing::Full {
                            pixels: [4; 32],
                            dpi: Some(200),
                        },
                    }
                    .encode(FP)?,
                );
            }
            options.bounds.pixels = 64;
        }
        run(&mut mem, &Script::new(&pages, &log), mode, &options)?;
        if fitted {
            assert_eq!(mem.of_kind("drawn").len(), 4);
        }
        assert_eq!(
            mem.of_kind("recognized").len(),
            if clean { 2 } else { 0 },
            "{mode:?}"
        );
        assert_eq!(
            mem.coverage.recognized,
            if clean { 2 } else { 0 },
            "{mode:?}"
        );
        if !clean {
            assert_eq!(
                mem.row(&recognize_attempt("pdf", 1, &options)),
                Attempts {
                    deaths: 1,
                    timeouts: 0
                },
                "{mode:?}: death belongs to page one"
            );
            assert_eq!(
                mem.row(&recognize_attempt("pdf", 2, &options)),
                Attempts::default(),
                "{mode:?}: page two counted"
            );
        }
    }
    Ok(())
}

/// The 18-page file of C6 and C7, recognised by a runner answering every page.
fn eighteen_pages(log: &Log) -> Result<Mem> {
    let pages: Vec<String> = (1..=18).map(|n| n.to_string()).collect();
    let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
    let mut mem = Mem::new("picture", &pages, log);
    let draws: Vec<Draw> = (1..=18).map(|n| Draw::Pixels(n, "")).collect();
    run(
        &mut mem,
        &Script::new(&draws, log),
        Mode::Normal,
        &options(),
    )?;
    assert_eq!(mem.of_kind("recognized").len(), 18);
    Ok(mem)
}
/// C6: no provisional answer is kept across a portion commit: the sixteenth answer is
/// settled into the first portion, and the next portion starts a fresh runner.
#[test]
fn no_provisional_answer_crosses_a_portion_commit() -> Result<()> {
    let log = Log::default();
    eighteen_pages(&log)?;
    let first = log
        .borrow()
        .iter()
        .find(|e| matches!(e, Event::Commit { .. }))
        .cloned();
    assert_eq!(
        first,
        Some(Event::Commit {
            drawn: 16,
            recognized: 16,
            served: false
        })
    );
    assert_eq!(count(&log, |e| *e == Event::Start), 2);
    Ok(())
}
/// C7: a portion ends after 16 page decisions: committed before the seventeenth page is
/// drawn, and also at the commit's byte budget.
#[test]
fn a_portion_ends_after_sixteen_page_decisions() -> Result<()> {
    let log = Log::default();
    eighteen_pages(&log)?;
    let events = log.borrow();
    let at = |e: Event| events.iter().position(|x| *x == e).unwrap();
    let commit = events
        .iter()
        .position(|e| matches!(e, Event::Commit { .. }))
        .unwrap();
    assert!(at(Event::Draw(16)) < commit && commit < at(Event::Draw(17)));
    drop(events);
    // A budget reached by every kept record commits after each page decision.
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    mem.budget = 1;
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    let events = log.borrow();
    let commits: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, Event::Commit { .. }))
        .collect();
    assert_eq!(
        commits[..2],
        [
            &Event::Commit {
                drawn: 1,
                recognized: 1,
                served: false
            },
            // The last decision is committed with the text: a kill between them would leave
            // the file counted as recognized, without its text and with nothing due.
            &Event::Commit {
                drawn: 2,
                recognized: 2,
                served: true
            }
        ]
    );
    Ok(())
}

/// C8: without models the place's last complete composition keeps serving: not one an
/// older model made, whatever the catalogue's order; no file is opened, no runner started.
#[test]
fn without_models_the_last_complete_composition_keeps_serving() -> Result<()> {
    for changed_model in [true, false] {
        let log = Log::default();
        let mut mem = Mem::new("pdf", &["1"], &log);
        mem.add(
            Drawn {
                page: "1".into(),
                maker: "render 2".into(),
                bounds: drawing_bounds(&program()),
                drawing: Drawing::Full {
                    pixels: [4; 32],
                    dpi: None,
                },
            }
            .encode(FP)?,
        );
        let old_model = scan_model::maker().replace("cdcccc3d", "00000000");
        let new_model = if changed_model {
            old_model.replace("00000000", "cdcccc3d")
        } else {
            old_model.clone()
        };
        let mut program = program();
        for (model, word) in [(&old_model, "oldonlyword"), (&new_model, "newonlyword")] {
            mem.add(recognized_bytes(FP, &[4; 32], model, &[line(word)])?);
            if !changed_model && word == "newonlyword" {
                program.chars -= 1;
            }
            mem.compose_and_serve(&["1"], "render 2", model, &program);
        }
        let served = mem.served.clone();
        // Both bounds-shaped full records serve. Catalog order must not choose an older one.
        run(&mut mem, &Script::new(&[], &log), Mode::Normal, &bare())?;
        assert_eq!(mem.served, served);
        if changed_model {
            assert!(mem.served_text().contains("newonlyword"));
        }
        assert_eq!(count(&log, |e| matches!(e, Event::Open | Event::Spawn)), 0);
    }
    // A page whose drawing no longer serves cannot be completed without models: the last
    // composition serves on, and the page waits for models.
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let mut low = options();
    low.bounds.pixels = 10;
    run(
        &mut mem,
        &Script::new(&[Draw::Over], &log),
        Mode::Normal,
        &low,
    )?;
    let served = mem.served.clone().expect("cut pixels composition");
    run(
        &mut mem,
        &Script::new(&[Draw::Over], &log),
        Mode::Normal,
        &bare(),
    )?;
    assert_eq!(mem.served.as_ref(), Some(&served));
    assert_eq!(mem.coverage.waiting, 1);
    assert_eq!(
        mem.coverage.reasons,
        BTreeMap::from([(NOT_SUPPLIED.into(), 1)])
    );
    assert_eq!(count(&log, |e| *e == Event::Open), 1);
    assert_eq!(count(&log, |e| *e == Event::Spawn), 1);
    Ok(())
}

// The stage's tests moved from the engine (crates/engine/src/scans.rs at a12e717).

#[test]
fn fitted_drawings_follow_bounds_and_prefer_recognition_then_dpi() -> Result<()> {
    let bounds = "file-bytes=100;memory-bytes=200;pixels=300";
    let entry = |dpi: Option<u16>, hash: u8| -> Result<Entry> {
        let mut parts = BTreeMap::from([
            ("outcome".into(), b"full".to_vec()),
            ("pixels".into(), hex(&[hash; 32]).into_bytes()),
        ]);
        if let Some(dpi) = dpi {
            parts.insert("notes".into(), format!("dpi {dpi}").into_bytes());
        }
        Ok(Entry::read(&record_bytes(
            FP, "drawn", b"1", "render 2", bounds, &parts,
        )?)?)
    };
    let mut catalog = vec![entry(Some(150), 1)?, entry(Some(299), 2)?];
    let choose = |catalog: &[Entry], new: &str| {
        drawn_choice(
            catalog,
            "1",
            "render 2",
            &scan_model::maker(),
            &Bounds::parse(new),
        )
        .and_then(|r| drawn_pixels(&r.drawing).map(|p| hex(p)))
    };
    assert_eq!(choose(&catalog, bounds), Some(hex(&[2; 32])));
    for raised in [
        "file-bytes=101;memory-bytes=200;pixels=300",
        "file-bytes=100;memory-bytes=201;pixels=300",
        "file-bytes=100;memory-bytes=200;pixels=301",
    ] {
        assert_eq!(choose(&catalog, raised), None);
    }
    assert!(choose(&catalog, "file-bytes=99;memory-bytes=199;pixels=299").is_some());
    catalog.push(entry(None, 3)?);
    assert_eq!(choose(&catalog, bounds), Some(hex(&[3; 32])));
    catalog.push(Entry::read(&recognized_bytes(
        FP,
        &[1; 32],
        &scan_model::maker(),
        &[],
    )?)?);
    assert_eq!(choose(&catalog, bounds), Some(hex(&[1; 32])));
    assert_eq!(
        choose(&catalog, "file-bytes=101;memory-bytes=201;pixels=301"),
        Some(hex(&[3; 32]))
    );
    Ok(())
}

#[test]
fn waiting_reason_follows_supplied_models() {
    let mut options = bare();
    assert_eq!(waiting_reason(&options), NOT_SUPPLIED);
    options.models = Some("models".into());
    assert_eq!(waiting_reason(&options), NOT_SUPPLIED);
    options.runtime = Some("runtime".into());
    assert_eq!(waiting_reason(&options), WAITING);
}

#[test]
fn without_models_raised_chars_recomposes_the_last_served_model() -> Result<()> {
    for missing_page in [false, true] {
        let log = Log::default();
        let mut mem = Mem::new("pdf", &["1", "2"], &log);
        let latest = scan_model::maker().replace("00000000", "cdcccc3d");
        let mut program = program();
        for (model, word, chars) in [
            (scan_model::maker(), "oldermodelword", program.chars),
            (latest.clone(), "latestmodelword", 31),
        ] {
            for page in ["1", "2"] {
                let drawing = if missing_page && page == "2" {
                    Drawing::OverPixels
                } else {
                    Drawing::Full {
                        pixels: [4; 32],
                        dpi: None,
                    }
                };
                let bytes = Drawn {
                    page: page.into(),
                    maker: "render 2".into(),
                    bounds: drawing_bounds(&program),
                    drawing,
                }
                .encode(FP)?;
                mem.add(bytes);
            }
            mem.add(recognized_bytes(
                FP,
                &[4; 32],
                &model,
                &[line(&(word.to_owned() + " ").repeat(20))],
            )?);
            program.chars = chars;
            mem.compose_and_serve(&["1", "2"], "render 2", &model, &program);
        }
        let served = mem.served.clone();
        let mut options = bare();
        options.bounds.chars = 10000;
        if missing_page {
            options.bounds.pixels += 1;
        }
        run(&mut mem, &Script::new(&[], &log), Mode::Normal, &options)?;
        assert_eq!(count(&log, |e| *e == Event::Spawn), 0);
        assert_eq!(
            mem.coverage.requested,
            BTreeMap::from([(latest.clone(), 2)])
        );
        assert_eq!(mem.coverage.served, BTreeMap::from([(latest.clone(), 2)]));
        if missing_page {
            assert_eq!(mem.served, served);
            assert_eq!(mem.coverage.waiting, 1);
        } else {
            let bytes = mem.served_bytes();
            let r = Record::read(&bytes, bytes.len(), None)?;
            assert_eq!(text(&r, "outcome")?, "full");
            assert_eq!(text(&r, "text")?.matches("latestmodelword").count(), 40);
        }
        assert!(mem.served_text().contains("latestmodelword"));
        assert!(!mem.served_text().contains("oldermodelword"));
    }
    Ok(())
}

#[test]
fn malformed_lines_are_refused_before_confidence_filtering() {
    let lines = [Line {
        text: "bad".into(),
        corners: [[0., 0.]; 4],
        confidence: -0.1,
    }];
    assert!(recognized_bytes(FP, &[4; 32], &scan_model::maker(), &lines).is_err());
}

/// Two pages of `render 1` drawn full of pixels `[4; 32]`, recognised `é 雪` (or no text).
fn pages(mem: &mut Mem, outcome: &str, program: &Program) -> Result<()> {
    for page in ["1", "2"] {
        mem.add(
            Drawn {
                page: page.into(),
                maker: "render 1".into(),
                bounds: drawing_bounds(program),
                drawing: Drawing::Full {
                    pixels: [4; 32],
                    dpi: None,
                },
            }
            .encode(FP)?,
        );
    }
    let lines = if outcome == "full" {
        vec![Line {
            text: "é 雪".into(),
            corners: [[0., 0.]; 4],
            confidence: 0.9,
        }]
    } else {
        Vec::new()
    };
    mem.add(recognized_bytes(
        FP,
        &[4; 32],
        &scan_model::maker(),
        &lines,
    )?);
    Ok(())
}
/// A drawing outcome as its record writes it.
fn test_drawing(outcome: &str) -> Drawing {
    match outcome {
        "full" => Drawing::Full {
            pixels: [4; 32],
            dpi: None,
        },
        "over pixels" => Drawing::OverPixels,
        "died" => Drawing::Died,
        failed => Drawing::Failed(failed.trim_start_matches("failed ").into()),
    }
}
/// The composition of the place's reader record and its pages under `program`, as a run
/// makes it from the current choice of every page.
fn compose(mem: &Mem, reader: &[u8], pages: &[&str], drawing: &str, program: &Program) -> Vec<u8> {
    compose_for(mem, reader, pages, drawing, &scan_model::maker(), program)
}
fn compose_for(
    mem: &Mem,
    reader: &[u8],
    pages: &[&str],
    drawing: &str,
    model: &str,
    program: &Program,
) -> Vec<u8> {
    let catalog = mem.catalog();
    let pages: Vec<String> = pages.iter().map(|p| p.to_string()).collect();
    let request = Request {
        drawing: drawing.into(),
        model: model.into(),
        reset: String::new(),
    };
    let sources = decide::sources(
        &catalog,
        &key_of(reader),
        &pages,
        &request,
        &drawing_bounds(program),
        &Default::default(),
    )
    .expect("every page decided");
    let reader = Record::read(reader, reader.len(), None).unwrap();
    let maker = Composed::new(std::str::from_utf8(reader.maker).unwrap(), drawing, model);
    decide::compose(
        &catalog,
        &reader,
        &maker,
        &sources,
        program.chars as u64,
        &mut |pixels, m| match decide::recognition(&catalog, pixels, m) {
            Some((key, _)) => stored(mem, key, "missing").map(Some),
            None => Ok(None),
        },
    )
    .unwrap()
}

#[test]
fn composition_preserves_equal_offsets_utf8_tail_and_fields() -> Result<()> {
    let log = Log::default();
    let reader = reader_bytes(
        "pdf",
        BTreeMap::from([
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), "base\nTAIL 雪".as_bytes().to_vec()),
            (
                "marks".into(),
                b"0 page 1\n0 page 2\n5 after-pages\n".to_vec(),
            ),
            ("field-author".into(), b"Author".to_vec()),
            ("to-recognize".into(), b"1\n2\n".to_vec()),
            ("notes".into(), b"reader note\n".to_vec()),
        ]),
    );
    let mut mem = Mem::with_reader("pdf", reader.clone(), &log);
    pages(&mut mem, "full", &program())?;
    let bytes = compose(&mem, &reader, &["1", "2"], "render 1", &program());
    let r = Record::read(&bytes, bytes.len(), None)?;
    r.validate().unwrap();
    assert_eq!(text(&r, "text")?, "é 雪\né 雪\nbase\nTAIL 雪");
    assert_eq!(text(&r, "field-author")?, "Author");
    assert!(text(&r, "notes")?.contains("reader note"));
    assert_eq!(text(&r, "marks")?, "0 page 1\n7 page 2\n19 after-pages\n");
    Ok(())
}

#[test]
fn composition_chars_cut_wins_and_missing_marks_are_named() -> Result<()> {
    let log = Log::default();
    let reader = reader_bytes(
        "pdf",
        BTreeMap::from([
            ("outcome".into(), b"cut chars".to_vec()),
            ("text".into(), b"base".to_vec()),
            ("marks".into(), b"0 page 1\n".to_vec()),
            ("to-recognize".into(), b"1\n2\n".to_vec()),
        ]),
    );
    let mut mem = Mem::with_reader("pdf", reader.clone(), &log);
    pages(&mut mem, "full", &program())?;
    let mut program = program();
    program.chars = 2;
    let bytes = compose(&mem, &reader, &["1", "2"], "render 1", &program);
    let r = Record::read(&bytes, bytes.len(), None)?;
    r.validate().unwrap();
    assert_eq!(text(&r, "text")?, "é ");
    assert_eq!(text(&r, "outcome")?, "cut chars");
    assert!(text(&r, "notes")?.contains("page 2: page mark removed"));
    assert!(text(&r, "notes")?.contains("reader cut chars"));
    assert_eq!(r.bounds, b"chars=2");
    Ok(())
}

#[test]
fn scan_reuse_compares_each_bound_and_full_decisions_win() {
    let old = "file-bytes=100;memory-bytes=200;pixels=300";
    let serves = |outcome, old, new| {
        let draw = Drawn {
            page: "1".into(),
            maker: "render 1".into(),
            bounds: Bounds::parse(old),
            drawing: test_drawing(outcome),
        };
        decide::drawn_serves(&draw, &Bounds::parse(new))
    };
    for raised in [
        "file-bytes=101;memory-bytes=200;pixels=300",
        "file-bytes=100;memory-bytes=201;pixels=300",
        "file-bytes=100;memory-bytes=200;pixels=301",
    ] {
        for outcome in ["over pixels", "died"] {
            assert!(!serves(outcome, old, raised));
        }
        for outcome in ["full", "failed decoder"] {
            assert!(serves(outcome, old, raised));
        }
    }
    assert!(serves("over pixels", old, old));
}

/// The system's program reads a photo slightly differently after an update. Its words stay.
#[test]
fn a_photo_the_system_read_is_known_by_its_file_whatever_its_pixels() {
    let page = |fill: u8, notes: String| {
        pixel_hash(&Pixels {
            width: 2,
            height: 1,
            gray: vec![fill; 2],
            notes,
        })
    };
    let photo = |file: u8| crate::photo::notes(&[file; 32]);
    assert_eq!(page(1, photo(7)), page(2, photo(7)));
    assert_ne!(page(1, photo(7)), page(1, photo(8)));
    assert_ne!(page(1, String::new()), page(2, String::new()));
}

#[test]
fn pixel_identity_includes_dimensions_and_attempts_keep_separate_counts() -> Result<()> {
    let pixels = Pixels {
        width: 2,
        height: 1,
        gray: vec![1, 2],
        notes: String::new(),
    };
    let turned = Pixels {
        width: 1,
        height: 2,
        gray: vec![1, 2],
        notes: String::new(),
    };
    assert_ne!(pixel_hash(&pixels), pixel_hash(&turned));
    let a = attempt_key(
        &FP,
        b"recognize",
        &pixel_hash(&pixels),
        &scan_model::maker(),
        "bounds",
    );
    assert_ne!(
        a,
        attempt_key(
            &[8; 32],
            b"recognize",
            &pixel_hash(&pixels),
            &scan_model::maker(),
            "bounds"
        )
    );
    let died = || Ok(Vec::new());
    let s = decide::settle(Outcome::Died, Attempts::default(), died)?;
    assert_eq!(
        s.counts,
        Some(Attempts {
            deaths: 1,
            timeouts: 0
        })
    );
    let s = decide::settle(Outcome::Timeout, s.counts.unwrap(), died)?;
    assert_eq!(
        s.counts,
        Some(Attempts {
            deaths: 1,
            timeouts: 1
        })
    );
    let s = decide::settle(Outcome::Died, s.counts.unwrap(), died)?;
    let kept = s.counts.unwrap();
    assert_eq!((kept.deaths, kept.timeouts), (2, 1));
    assert_eq!(Attempts::decode(Some(&kept.encode()))?, kept);
    Ok(())
}

#[test]
fn lowered_pixels_and_raised_chars_keep_the_chosen_recognition() -> Result<()> {
    // The plain sequence can reuse its full composition; raising chars must instead
    // compose from retained pages. The sources tell the over-pixels composition from the
    // recognised one, so the last case no longer serves the first composition (D3, R3 gone).
    let default_chars = program().chars;
    for (middle_chars, final_chars, keeps_word) in [
        (default_chars, default_chars, true),
        (31, 10000, true),
        (31, default_chars, true),
    ] {
        let log = Log::default();
        let mut mem = Mem::new("pdf", &["1"], &log);
        let mut program = program();
        program.pixels = 1;
        mem.add(
            Drawn {
                page: "1".into(),
                maker: "render 2".into(),
                bounds: drawing_bounds(&program),
                drawing: Drawing::OverPixels,
            }
            .encode(FP)?,
        );
        mem.compose_and_serve(&["1"], "render 2", &scan_model::maker(), &program);
        program.pixels = self::program().pixels;
        program.chars = middle_chars;
        mem.add(
            Drawn {
                page: "1".into(),
                maker: "render 2".into(),
                bounds: drawing_bounds(&program),
                drawing: Drawing::Full {
                    pixels: [4; 32],
                    dpi: None,
                },
            }
            .encode(FP)?,
        );
        mem.add(recognized_bytes(
            FP,
            &[4; 32],
            &scan_model::maker(),
            &[line(&"retainedboundword ".repeat(20))],
        )?);
        mem.compose_and_serve(&["1"], "render 2", &scan_model::maker(), &program);
        let mut options = bare();
        options.bounds.pixels = 1;
        options.bounds.chars = final_chars;
        run(&mut mem, &Script::new(&[], &log), Mode::Normal, &options)?;
        assert_eq!(
            mem.served_text().contains("retainedboundword"),
            keeps_word,
            "middle chars={middle_chars}, final chars={final_chars}"
        );
    }
    Ok(())
}

#[test]
fn page_record_unknown_parts_remain_opaque() -> Result<()> {
    for kind in ["drawn", "recognized"] {
        let (given, maker, bounds, outcome) = if kind == "drawn" {
            (
                b"1".to_vec(),
                "render 1".into(),
                drawing_bounds(&program()).to_string(),
                "over pixels",
            )
        } else {
            (vec![4; 32], scan_model::maker(), String::new(), "no-text")
        };
        let mut parts = BTreeMap::from([
            ("outcome".into(), outcome.as_bytes().to_vec()),
            ("to-recognize".into(), vec![255]),
        ]);
        if kind == "drawn" {
            parts.insert("notes".into(), vec![255]);
        }
        let bytes = record_bytes(FP, kind, &given, &maker, &bounds, &parts)?;
        assert!(Record::read(&bytes, bytes.len(), None)?.validate().unwrap());
        Entry::read(&bytes)?;
    }
    Ok(())
}

/// `check` composes a composition again from what its `sources` name and compares the bytes;
/// every page line needs a `drawn` record of that outcome; unserved compositions too.
#[test]
fn check_composes_again_and_requires_each_page_line_drawn() -> Result<()> {
    let log = Log::default();
    let reader = reader_bytes(
        "pdf",
        BTreeMap::from([
            ("outcome".into(), b"no-text".to_vec()),
            ("to-recognize".into(), b"1\n2\n".to_vec()),
        ]),
    );
    let mut mem = Mem::with_reader("pdf", reader.clone(), &log);
    pages(&mut mem, "full", &program())?;
    let bytes = compose(&mem, &reader, &["1", "2"], "render 1", &program());
    let r = Record::read(&bytes, bytes.len(), None)?;
    assert_eq!(r.kind, "composed");
    assert!(check(&mem, &r)?);
    // Changed text under the same key.
    let parts = r
        .parts
        .iter()
        .map(|p| {
            let bytes = if p.name == "text" {
                "é 雪\nchanged\n".as_bytes().to_vec()
            } else {
                p.bytes.to_vec()
            };
            (p.name.to_owned(), bytes)
        })
        .collect();
    let changed = jsr_record::encode(
        &jsr_record::Key {
            fingerprint: FP,
            kind: r.kind,
            form: r.form,
            given: r.given,
            maker: r.maker,
            bounds: r.bounds,
        },
        &parts_of(&parts),
    )?;
    let changed = Record::read(&changed, changed.len(), None)?;
    changed.validate().unwrap();
    assert!(check(&mem, &changed).is_err());
    // A source gone: the recognition, a drawing, the reader record.
    for kind in ["recognized", "drawn", "text"] {
        let mut gone = Mem::with_reader("pdf", reader.clone(), &log);
        pages(&mut gone, "full", &program())?;
        let first = gone.of_kind(kind).remove(0);
        gone.kept.remove(&key_of(&first));
        assert!(check(&gone, &r).is_err(), "{kind} gone");
    }
    // A page line names a drawing outcome no `drawn` record of the page holds.
    let mut over = Mem::with_reader("pdf", reader.clone(), &log);
    for page in ["1", "2"] {
        over.add(
            Drawn {
                page: page.into(),
                maker: "render 1".into(),
                bounds: drawing_bounds(&program()),
                drawing: Drawing::OverPixels,
            }
            .encode(FP)?,
        );
    }
    let bytes = compose(&over, &reader, &["1", "2"], "render 1", &program());
    let r = Record::read(&bytes, bytes.len(), None)?;
    assert!(check(&over, &r)?);
    let drawn = over.of_kind("drawn").remove(0);
    let d = Record::read(&drawn, drawn.len(), None)?
        .drawn()
        .unwrap()
        .unwrap();
    over.kept.remove(&key_of(&drawn));
    over.add(
        Drawn {
            drawing: Drawing::Died,
            ..d
        }
        .encode(FP)?,
    );
    assert!(check(&over, &r).is_err());
    Ok(())
}
fn parts_of(parts: &BTreeMap<String, Vec<u8>>) -> Vec<jsr_record::Part<'_>> {
    parts
        .iter()
        .map(|(name, bytes)| jsr_record::Part { name, bytes })
        .collect()
}

/// A page drawn again in a later run (its fitted drawing no longer serves under raised
/// bounds) gives pixels recognised in an earlier run: they go to no runner again.
#[test]
fn pixels_recognised_earlier_are_not_sent_again_when_drawn_again() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("pdf", &["1"], &log);
    let mut low = program();
    low.pixels = 64;
    let hash = pixel_hash(&pixels(1));
    mem.add(
        Drawn {
            page: "1".into(),
            maker: "render 2".into(),
            bounds: drawing_bounds(&low),
            drawing: Drawing::Full {
                pixels: hash,
                dpi: Some(200),
            },
        }
        .encode(FP)?,
    );
    mem.add(recognized_bytes(
        FP,
        &hash,
        &scan_model::maker(),
        &[line("earlierword")],
    )?);
    run(
        &mut mem,
        &Script::new(&[Draw::Pixels(1, "")], &log),
        Mode::Normal,
        &options(),
    )?;
    assert_eq!(count(&log, |e| *e == Event::Draw(1)), 1);
    assert_eq!(recognitions(&log), []);
    assert_eq!(mem.of_kind("drawn").len(), 2);
    assert_eq!(mem.of_kind("recognized").len(), 1);
    assert!(mem.served_text().contains("earlierword"));
    Ok(())
}

// The cases of tests/COVERAGE.md, which need no real model.

fn kinds(mem: &Mem) -> BTreeMap<Vec<u8>, Vec<u8>> {
    mem.kept
        .iter()
        .filter(|(_, b)| {
            matches!(
                Record::read(b, b.len(), None).unwrap().kind,
                "drawn" | "recognized"
            )
        })
        .map(|(k, b)| (k.clone(), b.clone()))
        .collect()
}
fn outcome(bytes: &[u8]) -> String {
    let r = Record::read(bytes, bytes.len(), None).unwrap();
    text(&r, "outcome").unwrap().to_owned()
}

/// P6-1 blank-completes-once.
#[test]
fn a_blank_page_is_kept_no_text_and_never_tried_again() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(255, "")], &log);
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    let recognized = mem.of_kind("recognized");
    assert_eq!(recognized.len(), 1);
    assert_eq!(outcome(&recognized[0]), "no-text");
    assert_eq!(outcome(&mem.served_bytes()), "no-text");
    let (kept, rows, served) = (mem.kept.clone(), mem.rows.clone(), mem.served.clone());
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_eq!(recognitions(&log), [255]);
    assert_eq!(
        (mem.kept.clone(), mem.rows.clone(), mem.served.clone()),
        (kept, rows, served)
    );
    Ok(())
}

/// P6-1 chars-cut-and-raised: cut at 31 characters; raising chars composes again from the
/// kept pages, with no drawing and no recognition.
#[test]
fn chars_cut_then_raised_composes_again_without_recognising() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    let text: &'static str = "éé p6alpha éé p6alpha éé p6alpha éé p6alpha éé p6alpha";
    let mut options = options();
    options.bounds.chars = 31;
    run(&mut mem, &drawer, Mode::Text(text), &options)?;
    assert_eq!(outcome(&mem.served_bytes()), "cut chars");
    assert_eq!(mem.served_text().chars().count(), 31);
    let drawn = mem.of_kind("drawn");
    options.bounds.chars = 10000;
    run(&mut mem, &drawer, Mode::Text(text), &options)?;
    assert_eq!(recognitions(&log), [1], "raising chars recognised again");
    assert_eq!(count(&log, |e| matches!(e, Event::Draw(_))), 1);
    assert_eq!(
        mem.of_kind("drawn"),
        drawn,
        "raising chars changed drawings"
    );
    assert_eq!(outcome(&mem.served_bytes()), "full");
    assert_eq!(mem.served_text(), format!("{text}\n"));
    Ok(())
}

/// P6-3 pixel-ceiling-raise-lower: over the ceiling a page is kept `over pixels` and the
/// composition is cut; a raised ceiling draws and recognises it; lowered again, the kept
/// full result serves on.
#[test]
fn a_pixel_ceiling_raised_draws_again_and_lowered_keeps_the_full_result() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let mut low = options();
    low.bounds.pixels = 10;
    run(
        &mut mem,
        &Script::new(&[Draw::Over], &log),
        Mode::Normal,
        &low,
    )?;
    assert!(
        recognitions(&log).is_empty(),
        "over-ceiling page recognised"
    );
    let drawn = mem.of_kind("drawn");
    assert_eq!(drawn.len(), 1);
    assert_eq!(outcome(&drawn[0]), "over pixels");
    assert_eq!(outcome(&mem.served_bytes()), "cut pixels");
    let full = Script::new(&[Draw::Pixels(1, "")], &log);
    run(&mut mem, &full, Mode::Normal, &options())?;
    assert_eq!(recognitions(&log), [1], "raised ceiling did not retry");
    assert_eq!(mem.served_text(), "word1\n");
    run(
        &mut mem,
        &Script::new(&[Draw::Over], &log),
        Mode::Normal,
        &low,
    )?;
    assert_eq!(
        recognitions(&log),
        [1],
        "lowered ceiling discarded the full result"
    );
    assert_eq!(mem.served_text(), "word1\n");
    Ok(())
}

/// P6-3 bound-matrix: raising any one bound recomputes no serving recognition (full,
/// no-text, died); an over-pixels drawing is drawn again under each raised drawing bound.
#[test]
fn raised_bounds_keep_serving_results_and_draw_over_pixels_again() -> Result<()> {
    for result in ["full", "no-text", "died", "over pixels"] {
        for bound in ["file-bytes", "memory-bytes", "pixels", "chars"] {
            let log = Log::default();
            let mut mem = Mem::new("picture", &["1"], &log);
            let over = result == "over pixels";
            let drawer = Script::new(
                &[match result {
                    "over pixels" => Draw::Over,
                    "no-text" => Draw::Pixels(255, ""),
                    _ => Draw::Pixels(1, ""),
                }],
                &log,
            );
            let mode = if result == "died" {
                Mode::Die
            } else {
                Mode::Normal
            };
            let mut base = options();
            base.bounds.pixels = if over { 10 } else { 100_000 };
            run(&mut mem, &drawer, mode, &base)?;
            if result == "died" {
                run(&mut mem, &drawer, mode, &base)?;
            }
            let before = kinds(&mem);
            let attempts = recognitions(&log).len();
            let b = &mut base.bounds;
            match bound {
                "file-bytes" => b.file_bytes += 1,
                "memory-bytes" => b.memory_bytes += 1,
                "pixels" => b.pixels = if over { 11 } else { 200_000 },
                _ => b.chars += 1,
            }
            run(&mut mem, &drawer, mode, &base)?;
            let after = kinds(&mem);
            assert_eq!(recognitions(&log).len(), attempts, "{result} {bound}");
            if over && bound != "chars" {
                assert_eq!(
                    mem.of_kind("drawn").len(),
                    2,
                    "raised {bound} did not draw over pixels again"
                );
            } else {
                assert_eq!(after, before, "serving record changed under {bound}");
            }
        }
    }
    Ok(())
}

/// P6-4 death-timeout-death: a time-out between two deaths keeps nothing, and the second
/// death keeps `died`.
#[test]
fn death_timeout_death_keeps_died_at_the_second_death() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    run(&mut mem, &drawer, Mode::Die, &options())?;
    run(&mut mem, &drawer, Mode::Hang, &options())?;
    assert!(
        mem.of_kind("recognized").is_empty(),
        "time-out kept or counted a death"
    );
    run(&mut mem, &drawer, Mode::Die, &options())?;
    let recognized = mem.of_kind("recognized");
    assert_eq!(recognized.len(), 1);
    assert_eq!(outcome(&recognized[0]), "died");
    Ok(())
}

/// P6-4 duplicate-page-copy-attempt-identity (one place): the same pixels on three pages
/// make one attempt a run; the second run's death is the second, kept `died`.
#[test]
fn repeated_pages_make_one_attempt_a_run() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2", "3"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""); 3], &log);
    run(&mut mem, &drawer, Mode::Die, &options())?;
    assert_eq!(recognitions(&log), [1]);
    assert!(mem.of_kind("recognized").is_empty());
    run(&mut mem, &drawer, Mode::Die, &options())?;
    assert_eq!(recognitions(&log), [1, 1]);
    let recognized = mem.of_kind("recognized");
    assert_eq!(recognized.len(), 1);
    assert_eq!(outcome(&recognized[0]), "died");
    assert_eq!(mem.of_kind("drawn").len(), 3);
    Ok(())
}

/// P6-3 unchanged-forced-move-copy (the stage's part): another place of the same content
/// draws and recognises nothing and serves the same composition.
#[test]
fn a_copy_of_a_recognised_file_recognises_nothing() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2", "3"], &log);
    let drawer = Script::new(
        &[
            Draw::Pixels(1, ""),
            Draw::Pixels(2, ""),
            Draw::Pixels(3, ""),
        ],
        &log,
    );
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    let mut copy = Mem::with_reader("picture", mem.kept[&mem.reader].clone(), &log);
    copy.kept = mem.kept.clone();
    let events = log.borrow().len();
    run(&mut copy, &drawer, Mode::Normal, &options())?;
    assert!(
        !log.borrow()[events..]
            .iter()
            .any(|e| matches!(e, Event::Open | Event::Draw(_) | Event::Spawn))
    );
    assert_eq!(copy.served, mem.served);
    assert_eq!(copy.kept, mem.kept);
    Ok(())
}

/// P6-5 unavailable-*: with no runner the pages wait with its reason, nothing is kept, the
/// file is not opened; a later run with a runner resumes them.
#[test]
fn an_unavailable_runner_leaves_pages_waiting_with_its_reason() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    run(&mut mem, &drawer, Mode::Unavailable, &options())?;
    assert!(mem.of_kind("recognized").is_empty() && mem.of_kind("drawn").is_empty());
    assert_eq!(mem.coverage.waiting, 1);
    assert_eq!(
        mem.coverage.reasons,
        BTreeMap::from([("runtime runtime: not a loadable library".into(), 1)])
    );
    assert_eq!(count(&log, |e| *e == Event::Open), 0);
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_eq!(mem.served_text(), "word1\n");
    Ok(())
}

/// P6-6 second-opening-*: a file gone, a link in its place, or changed before or during
/// the reading makes the place wait for its reader again, with nothing drawn or served.
#[test]
fn a_changed_file_at_the_second_opening_waits_for_its_reader() -> Result<()> {
    let refusals: [(Refusal, &str); 3] = [
        (
            || Opened::Unavailable,
            "source unavailable or replaced by a link",
        ),
        (|| Opened::ChangedBefore, "source changed before drawing"),
        (
            || Opened::ChangedDuring,
            "source changed during drawing opening",
        ),
    ];
    for (opening, reason) in refusals {
        let log = Log::default();
        let mut mem = Mem::new("picture", &["1"], &log);
        mem.opening = Some(opening);
        let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
        run(&mut mem, &drawer, Mode::Normal, &options())?;
        assert_eq!((mem.waits, mem.outcome.as_str()), (1, "waiting"));
        assert!(mem.served.is_none() && mem.of_kind("drawn").is_empty());
        assert_eq!(mem.coverage.reasons, BTreeMap::from([(reason.into(), 1)]));
        // The reader reads the file again; the next run recognises it.
        mem.opening = None;
        mem.outcome = "no-text".into();
        run(&mut mem, &drawer, Mode::Normal, &options())?;
        assert_eq!(mem.served_text(), "word1\n");
    }
    Ok(())
}

/// P6-8 unfinished-present (the stage's part): a file whose first sixteen pages are kept
/// recognises only its two missing pages.
#[test]
fn a_resumed_file_recognises_only_its_missing_pages() -> Result<()> {
    let log = Log::default();
    let pages: Vec<String> = (1..=18).map(|n| n.to_string()).collect();
    let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
    let mut mem = Mem::new("picture", &pages, &log);
    let draws: Vec<Draw> = (1..=18).map(|n| Draw::Pixels(n, "")).collect();
    let drawer = Script::new(&draws, &log);
    run(&mut mem, &drawer, Mode::HangAbove(16), &options())?;
    assert_eq!(mem.of_kind("recognized").len(), 16);
    assert!(mem.served.is_none(), "partial file served");
    let events = log.borrow().len();
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    let resumed: Vec<_> = log.borrow()[events..]
        .iter()
        .filter_map(|e| match e {
            Event::Recognize(b) => Some(*b),
            _ => None,
        })
        .collect();
    assert_eq!(resumed, [17, 18]);
    assert_eq!(mem.of_kind("recognized").len(), 18);
    assert!(mem.served_text().contains("word18"));
    Ok(())
}

// Routes (README, "Routes"): a scripted cheap reader beside the scripted heavy runner.

const CHEAP: &str = "tesseract 3;program=5.5.0;language=eng;data=0000000000000000000000000000000000000000000000000000000000000000;oem=1;psm=3";
/// Cheap readings by the page's byte: 1 a clean page of twelve words; 2 and 6 three doubtful
/// words; 4 a death; 5 a time-out; any other no word.
struct ScriptCheap {
    log: Log,
}
impl crate::cheap::Cheap for ScriptCheap {
    fn maker(&self) -> std::result::Result<String, String> {
        Ok(CHEAP.into())
    }
    fn read(&mut self, _: u32, _: u32, gray: &[u8], _: Option<u16>) -> crate::cheap::Reading {
        self.log.borrow_mut().push(Event::Cheap(gray[0]));
        match gray[0] {
            1 => crate::cheap::Reading::Read(vec![
                line("one two three four five six"),
                line("seven eight nine ten eleven twelve"),
            ]),
            2 => crate::cheap::Reading::Read(vec![Line {
                confidence: 0.5,
                ..line("maybe a word")
            }]),
            6 => crate::cheap::Reading::Read(vec![line("another word")]),
            4 => crate::cheap::Reading::Died,
            5 => crate::cheap::Reading::Timeout,
            _ => crate::cheap::Reading::Read(Vec::new()),
        }
    }
}
fn routed(route: crate::Route) -> Options {
    Options {
        route,
        cheap: Some(crate::cheap::Settings {
            program: "tesseract".into(),
            tessdata: "tessdata".into(),
            language: "eng".into(),
        }),
        ..options()
    }
}
fn run_routed(mem: &mut Mem, drawer: &Script, mode: Mode, options: &Options) -> Result<()> {
    let mut session = session(mode, &mem.log).with_cheap(Box::new(ScriptCheap {
        log: mem.log.clone(),
    }));
    let (kind, reader, served, outcome, coverage) = (
        mem.kind.clone(),
        mem.reader.clone(),
        mem.served.clone(),
        mem.outcome.clone(),
        mem.coverage.clone(),
    );
    let place = Place {
        kind: &kind,
        reader: &reader,
        served: served.as_deref(),
        outcome: &outcome,
        coverage: &coverage,
    };
    recognize(mem, &place, &mut session, drawer, options)?;
    session.close()?;
    mem.commit().map_err(StageError::Ledger)
}
fn served_record(mem: &Mem) -> (jsr_record::Composition, u32) {
    let served = mem.served_bytes();
    let r = Record::read(&served, served.len(), None).unwrap();
    (r.composition().unwrap().unwrap(), r.form)
}

/// Reading ahead leaves out what the kept records already hold: pages read by this reader (an
/// edition of it too) and pages whose drawing gave no pixels.
#[test]
fn reading_ahead_wants_only_the_pages_without_a_reading() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2", "3"], &log);
    let drawer = Script::new(
        &[Draw::Pixels(1, ""), Draw::Over, Draw::Pixels(3, "")],
        &log,
    );
    run_routed(
        &mut mem,
        &drawer,
        Mode::Normal,
        &routed(crate::Route::Cheap),
    )?;
    let pages = ["1", "2", "3", "4"].map(str::to_owned);
    let catalog = crate::stage::catalog(&mem, &FP)?;
    let unread =
        |maker: &str| crate::decide::unread(&catalog, &pages, maker, &|_| false, &|_| false);
    assert_eq!(unread(CHEAP), [4]);
    assert_eq!(unread(&CHEAP.replace(";program=", "-r0a;program=")), [4]);
    assert_eq!(
        unread(&CHEAP.replace("language=eng", "language=deu")),
        [1, 3, 4]
    );
    // A page whose tries are used up isn't wanted either.
    let other = CHEAP.replace("language=eng", "language=deu");
    let mut first = None;
    let spent = std::cell::RefCell::new(&mut first);
    let one = |pixels: &[u8; 32]| *spent.borrow_mut().get_or_insert(*pixels) == *pixels;
    assert_eq!(
        crate::decide::unread(&catalog, &pages, &other, &one, &|_| false),
        [3, 4]
    );
    Ok(())
}

/// What the stage tried in this run or will not try any more is no page to read ahead. A page
/// that failed once is one again in the next run.
#[test]
fn reading_ahead_leaves_out_pages_tried_in_this_run_or_out_of_tries() -> Result<()> {
    use crate::{decide::attempt_key, stage::wanted_ahead};
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2", "3"], &log);
    // A good page, a page the reader dies on, and an untouched one.
    let drawer = Script::new(
        &[
            Draw::Pixels(1, ""),
            Draw::Pixels(4, ""),
            Draw::Pixels(3, ""),
        ],
        &log,
    );
    let options = routed(crate::Route::Cheap);
    run_routed(&mut mem, &drawer, Mode::Normal, &options)?;
    let (kind, reader, outcome, coverage) = (
        mem.kind.clone(),
        mem.reader.clone(),
        mem.outcome.clone(),
        mem.coverage.clone(),
    );
    let place = Place {
        kind: &kind,
        reader: &reader,
        served: None,
        outcome: &outcome,
        coverage: &coverage,
    };
    let wanted = |mem: &Mem, attempted: &std::collections::BTreeSet<Vec<u8>>| {
        let rows = |key: &[u8]| mem.rows.get(key).cloned();
        wanted_ahead(mem, &place, rows, attempted, &options, CHEAP.into()).map(|(_, pages)| pages)
    };
    let mut attempted = std::collections::BTreeSet::new();
    assert_eq!(wanted(&mem, &attempted)?, [2]);
    let maker = Record::read(&mem.bytes(&reader).unwrap().unwrap(), usize::MAX, None)
        .map(|r| String::from_utf8_lossy(r.maker).into_owned())?;
    let request = crate::decide::request_for(&kind, &maker, &options, CHEAP.into());
    let catalog = crate::stage::catalog(&mem, &FP)?;
    let pixels = catalog
        .iter()
        .filter_map(crate::decide::Entry::drawn)
        .find(|d| d.page == "2")
        .and_then(|d| crate::decide::drawn_pixels(&d.drawing))
        .unwrap();
    let key = attempt_key(&FP, b"recognize", pixels, CHEAP, &request.reset);
    // The key is the one the stage counted the death under.
    assert!(mem.rows.contains_key(&key));
    attempted.insert(key.clone());
    assert!(wanted(&mem, &attempted)?.is_empty());
    // The next run has its tries left, until they are used up.
    attempted.clear();
    for (deaths, timeouts, left) in [(1, 2, true), (2, 0, false), (0, 3, false)] {
        let tries = crate::decide::Attempts { deaths, timeouts };
        mem.rows.insert(key.clone(), tries.encode());
        assert_eq!(!wanted(&mem, &attempted)?.is_empty(), left, "{tries:?}");
    }
    // A page without a drawing: wanted, unless its drawing failed in this run.
    let fresh = Mem::new("picture", &["1", "2"], &log);
    let mut attempted = std::collections::BTreeSet::new();
    let place = Place {
        reader: &fresh.reader,
        ..place
    };
    let wanted = |attempted: &std::collections::BTreeSet<Vec<u8>>| {
        wanted_ahead(&fresh, &place, |_| None, attempted, &options, CHEAP.into())
            .map(|(_, pages)| pages)
    };
    assert_eq!(wanted(&attempted)?, [1, 2]);
    attempted.insert(attempt_key(
        &FP,
        b"draw",
        b"1",
        &request.drawing,
        &request.reset,
    ));
    assert_eq!(wanted(&attempted)?, [2]);
    Ok(())
}

/// The cheap route reads every page with the cheap reader alone, whatever it finds, in one
/// composition (form 2) that `check` composes again, and a settled run reads nothing.
#[test]
fn the_cheap_route_reads_every_page_and_settles() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2", "3"], &log);
    let drawer = Script::new(
        &[
            Draw::Pixels(1, ""),
            Draw::Pixels(2, ""),
            Draw::Pixels(3, ""),
        ],
        &log,
    );
    let o = routed(crate::Route::Cheap);
    run_routed(&mut mem, &drawer, Mode::Normal, &o)?;
    assert_eq!(count(&log, |e| matches!(e, Event::Cheap(_))), 3);
    assert_eq!(count(&log, |e| matches!(e, Event::Spawn | Event::Start)), 0);
    let (c, form) = served_record(&mem);
    assert_eq!((form, c.maker.model.as_str()), (2, CHEAP));
    let hash = pixel_hash(&pixels(1));
    assert_eq!(c.sources.pages[0].1, jsr_record::PageSource::Pixels(hash));
    assert!(c.sources.to_string().contains(&format!(
        "1 pixels {} first\n",
        hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )));
    assert_eq!(
        mem.served_text(),
        "one two three four five six\nseven eight nine ten eleven twelve\nmaybe a word\n"
    );
    let served = mem.served_bytes();
    assert!(check(&mem, &Record::read(&served, served.len(), None)?)?);
    let (kept, rows) = (mem.kept.clone(), mem.rows.clone());
    let events = log.borrow().len();
    run_routed(&mut mem, &drawer, Mode::Normal, &o)?;
    // A run without route options keeps serving the route's composition, doing nothing.
    run(&mut mem, &drawer, Mode::Normal, &bare())?;
    assert!(
        log.borrow()[events..]
            .iter()
            .all(|e| matches!(e, Event::Commit { .. })),
        "{:?}",
        &log.borrow()[events..]
    );
    assert_eq!(
        (&mem.kept, &mem.rows, mem.served_bytes()),
        (&kept, &rows, served)
    );
    Ok(())
}

/// A page the cheap reader dies on twice, or runs out of time on three times, is decided as
/// failed with its cause, and the other page's text serves. No other reader is asked.
#[test]
fn a_failing_cheap_reading_is_decided_without_another_reader() -> Result<()> {
    for (fill, runs, note) in [(4, 2, "died twice"), (5, 3, "time-out limit")] {
        let log = Log::default();
        let mut mem = Mem::new("picture", &["1", "2"], &log);
        let drawer = Script::new(&[Draw::Pixels(fill, ""), Draw::Pixels(1, "")], &log);
        let o = routed(crate::Route::Cheap);
        for _ in 0..runs {
            run_routed(&mut mem, &drawer, Mode::Normal, &o)?;
        }
        assert_eq!((mem.coverage.waiting, mem.coverage.failed), (0, 1));
        assert_eq!(count(&log, |e| matches!(e, Event::Spawn | Event::Start)), 0);
        assert!(mem.served_text().starts_with("one two three"));
        let hash = pixel_hash(&pixels(fill));
        let failed = mem
            .kept
            .values()
            .map(|bytes| Record::read(bytes, bytes.len(), None))
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .find(|r| r.kind == "recognized" && r.given == hash)
            .expect("the decision on the failing page");
        assert_eq!(
            failed.recognized().unwrap().unwrap().outcome,
            Recognition::Died
        );
        assert!(crate::decide::text(&failed, "notes")?.contains(note));
        let events = count(&log, |e| matches!(e, Event::Cheap(_)));
        run_routed(&mut mem, &drawer, Mode::Normal, &o)?;
        assert_eq!(count(&log, |e| matches!(e, Event::Cheap(_))), events);
        let served = mem.served_bytes();
        assert!(check(&mem, &Record::read(&served, served.len(), None)?)?);
    }
    Ok(())
}

/// An earlier program's text of two readers: served and passed by `check` as it is, left
/// alone by a run without a reader, and read again once, whole, by a run with one. Its pending
/// request and winner rows ask for nothing.
#[test]
fn a_text_of_two_readers_serves_until_one_reader_reads_the_file_again() -> Result<()> {
    use crate::Route::*;
    let both = format!("adaptive 2 | {CHEAP} | {}", scan_model::maker());
    for route in [Cheap, Heavy] {
        let log = Log::default();
        let mut mem = Mem::new("picture", &["1", "2"], &log);
        let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
        run_routed(&mut mem, &drawer, Mode::Normal, &routed(Cheap))?;
        let hash = |fill| {
            let hash = pixel_hash(&pixels(fill));
            hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        let sources = format!(
            "reader {}\n1 pixels {} first\n2 pixels {} fallback\n",
            "09".repeat(32),
            hash(1),
            hash(2)
        );
        let old = jsr_record::encode(
            &jsr_record::Key {
                fingerprint: FP,
                kind: "composed",
                form: 2,
                given: &<[u8; 32]>::from(Sha256::digest(&sources)),
                maker: format!("picture 1 + pictures 1 + {both} + compose 1").as_bytes(),
                bounds: b"chars=10485760",
            },
            &[
                jsr_record::Part {
                    name: "outcome",
                    bytes: b"full",
                },
                jsr_record::Part {
                    name: "sources",
                    bytes: sources.as_bytes(),
                },
                jsr_record::Part {
                    name: "text",
                    bytes: b"old words",
                },
            ],
        )?;
        let key = key_of(&old);
        mem.kept.insert(key.clone(), old.clone());
        mem.served = Some(key);
        mem.coverage.served = BTreeMap::from([(both.clone(), 2)]);
        mem.coverage.requested = mem.coverage.served.clone();
        mem.rows
            .insert(crate::winner_key(&FP), both.clone().into_bytes());
        mem.rows.insert(
            crate::preferred_key(&FP),
            format!("preferred 1\n{both}\nreset\nrunner-a\nrecognition time-out").into_bytes(),
        );
        assert!(!check(&mem, &Record::read(&old, old.len(), None)?)?);
        assert_eq!(mem.served_text(), "old words");
        let (before, events) = (mem.coverage.clone(), log.borrow().len());
        for options in [bare(), {
            let mut o = bare();
            o.default = true;
            o
        }] {
            run(&mut mem, &drawer, Mode::Normal, &options)?;
            assert_eq!(mem.served_bytes(), old);
            assert_eq!(mem.coverage, before);
        }
        assert!(
            log.borrow()[events..]
                .iter()
                .all(|e| matches!(e, Event::Commit { .. }))
        );
        // A copy of the file waits for that reading too: a failure the own reader left does not
        // settle it without one.
        for fill in [1, 2] {
            mem.add(
                jsr_record::Recognized {
                    pixels: pixel_hash(&pixels(fill)),
                    maker: scan_model::maker(),
                    outcome: Recognition::Died,
                }
                .encode(FP, "", b"")?,
            );
        }
        let mut copy = Mem::with_reader("picture", mem.kept[&mem.reader].clone(), &log);
        copy.kept = mem.kept.clone();
        copy.rows = mem.rows.clone();
        let waiting = copy.coverage.clone();
        run(&mut copy, &drawer, Mode::Normal, &bare())?;
        assert_eq!((copy.served.clone(), &copy.coverage), (None, &waiting));
        // Changed content is read as ever, whatever text its place still serves.
        let mut changed = Mem::new("pdf", &["1"], &log);
        let other = {
            let r = Record::read(&old, old.len(), None)?;
            let maker = std::str::from_utf8(r.maker).unwrap().to_owned();
            jsr_record::encode(
                &jsr_record::Key {
                    fingerprint: [8; 32],
                    kind: "composed",
                    form: 2,
                    given: r.given,
                    maker: maker.as_bytes(),
                    bounds: r.bounds,
                },
                &r.parts,
            )?
        };
        let key = key_of(&other);
        changed.kept.insert(key.clone(), other);
        changed.served = Some(key);
        let waiting = changed.coverage.clone();
        run(&mut changed, &drawer, Mode::Normal, &bare())?;
        assert_ne!(changed.coverage, waiting);
        log.borrow_mut().clear();
        run_routed(&mut mem, &drawer, Mode::Normal, &personal(route))?;
        let read = |log: &Log| {
            (
                count(log, |e| matches!(e, Event::Cheap(_))),
                recognitions(log).len(),
            )
        };
        assert_eq!(read(&log), if route == Cheap { (2, 0) } else { (0, 2) });
        assert!(!mem.served_text().contains("old"));
        assert_eq!(mem.coverage.waiting, 0);
        let served = mem.served_bytes();
        assert!(check(&mem, &Record::read(&served, served.len(), None)?)?);
        run_routed(&mut mem, &drawer, Mode::Normal, &personal(route))?;
        assert_eq!(read(&log), if route == Cheap { (2, 0) } else { (0, 2) });
        assert_eq!(mem.served_bytes(), served);
    }
    Ok(())
}

/// A place new to an index (a move, a copy) whose content's route won before:
/// without route options it serves the same composition, composed again from the kept
/// readings, starting no reader.
#[test]
fn a_new_place_without_options_serves_the_winning_route() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
    run_routed(
        &mut mem,
        &drawer,
        Mode::Normal,
        &routed(crate::Route::Cheap),
    )?;
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    let served = mem.served_bytes();
    assert_eq!(served_record(&mem).0.maker.model, scan_model::maker());
    // The cheap composition of the same content, complete and kept beside it, does not win:
    // the route that last served does.
    let reader = mem.kept[&mem.reader].clone();
    let mut moved = Mem::with_reader("picture", reader, &log);
    moved.kept = mem.kept.clone();
    moved.rows = mem.rows.clone();
    let events = log.borrow().len();
    run(&mut moved, &drawer, Mode::Normal, &bare())?;
    assert_eq!(moved.served_bytes(), served);
    assert!(
        log.borrow()[events..]
            .iter()
            .all(|e| matches!(e, Event::Commit { .. }))
    );
    Ok(())
}

/// The pending preferred request is the content's, kept apart from the serving record: a run
/// without options projects it (its cause, its counts) and starts nothing; a new place of the
/// content with the stage rows shows the same.
#[test]
fn a_run_without_options_projects_the_pending_request() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
    run_routed(
        &mut mem,
        &drawer,
        Mode::Normal,
        &routed(crate::Route::Cheap),
    )?;
    run(&mut mem, &drawer, Mode::Unavailable, &options())?;
    let explicit = mem.coverage.clone();
    assert_eq!(explicit.waiting, 2, "{explicit:?}");
    let events = log.borrow().len();
    run(&mut mem, &drawer, Mode::Normal, &bare())?;
    assert_eq!(
        (
            mem.coverage.waiting,
            &mem.coverage.reasons,
            &mem.coverage.requested
        ),
        (explicit.waiting, &explicit.reasons, &explicit.requested)
    );
    assert!(
        log.borrow()[events..]
            .iter()
            .all(|e| matches!(e, Event::Commit { .. }))
    );
    let mut moved = Mem::with_reader("picture", mem.kept[&mem.reader].clone(), &log);
    moved.kept = mem.kept.clone();
    moved.rows = mem.rows.clone();
    run(&mut moved, &drawer, Mode::Normal, &bare())?;
    assert_eq!(moved.served_bytes(), mem.served_bytes());
    assert_eq!(
        (moved.coverage.waiting, &moved.coverage.reasons),
        (explicit.waiting, &explicit.reasons)
    );
    Ok(())
}

/// A complete reading serving the content keeps serving while another route still reads it.
#[test]
fn a_complete_owner_keeps_serving_until_another_route_completes() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(2, "")], &log);
    run_routed(
        &mut mem,
        &drawer,
        Mode::Normal,
        &routed(crate::Route::Cheap),
    )?;
    let owner = mem.served.clone();
    run(&mut mem, &drawer, Mode::Hang, &options())?;
    assert_eq!(mem.served, owner);
    assert_eq!(mem.coverage.waiting, 1, "{:?}", mem.coverage);
    run(&mut mem, &drawer, Mode::Normal, &options())?;
    assert_ne!(mem.served, owner);
    assert_eq!(mem.served_text(), "word2\n");
    Ok(())
}

// Personal runs: both readers' readings use the same persistent records, but a change of route must be a new reading, not a cache hit.
fn personal(route: crate::Route) -> Options {
    let mut o = if route == crate::Route::Heavy {
        options()
    } else {
        routed(route)
    };
    o.default = true;
    o
}

#[test]
fn the_personal_route_is_fixed_and_returning_reads_again() -> Result<()> {
    use crate::Route::*;
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
    for route in [Cheap, Heavy, Cheap, Heavy] {
        log.borrow_mut().clear();
        run_routed(&mut mem, &drawer, Mode::Normal, &personal(route))?;
        let (c, _) = served_record(&mem);
        assert!(route.serves(&c.maker.model, Some("eng")));
        assert_eq!(
            count(&log, |e| matches!(e, Event::Cheap(_))),
            if route == Heavy { 0 } else { 2 }
        );
        assert_eq!(
            recognitions(&log),
            match route {
                Heavy => vec![1, 2],
                Cheap => vec![],
            }
        );
        let saved = mem.served_bytes();
        assert!(check(&mem, &Record::read(&saved, saved.len(), None)?)?);
        log.borrow_mut().clear();
        run_routed(&mut mem, &drawer, Mode::Normal, &personal(route))?;
        assert_eq!(
            count(&log, |e| matches!(e, Event::Cheap(_) | Event::Recognize(_))),
            0
        );
        assert_eq!(saved, mem.served_bytes());
    }
    Ok(())
}

#[test]
fn a_new_route_keeps_the_file_then_retains_only_the_failed_page() -> Result<()> {
    use crate::Route::*;
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(5, "")], &log);
    run(&mut mem, &drawer, Mode::Text("earlier"), &personal(Heavy))?;
    let old = mem.served_bytes();
    for _ in 0..2 {
        run_routed(&mut mem, &drawer, Mode::Normal, &personal(Cheap))?;
        assert_eq!(mem.served_bytes(), old);
        assert_eq!(mem.coverage.waiting, 1);
    }
    run_routed(&mut mem, &drawer, Mode::Normal, &personal(Cheap))?;
    assert_eq!(mem.coverage.failed, 1);
    assert_eq!(mem.coverage.waiting, 0);
    let text = mem.served_text();
    assert!(text.contains("one two three"));
    assert_eq!(text.matches("earlier").count(), 1, "{text}");
    let saved = mem.served_bytes();
    let saved = Record::read(&saved, saved.len(), None)?;
    assert!(check(&mem, &saved)?);
    // Words kept from an earlier program's two readers cannot be composed again: not judged.
    // With that text gone as well it is damage.
    let mut earlier = Mem::with_reader("picture", mem.kept[&mem.reader].clone(), &log);
    earlier.kept = mem.kept.clone();
    earlier.kept.remove(&key_of(&old));
    assert!(check(&earlier, &saved).is_err());
    let one = Record::read(&old, old.len(), None)?;
    let maker = std::str::from_utf8(one.maker).unwrap().replace(
        &scan_model::maker(),
        &format!("adaptive 2 | {CHEAP} | {}", scan_model::maker()),
    );
    let sources = crate::decide::text(&one, "sources")?
        .lines()
        .map(|l| match l.contains(" pixels ") {
            true => format!("{l} first\n"),
            false => format!("{l}\n"),
        })
        .collect::<String>();
    let mut parts: BTreeMap<String, Vec<u8>> = one
        .parts
        .iter()
        .map(|p| (p.name.to_owned(), p.bytes.to_vec()))
        .collect();
    parts.insert("sources".into(), sources.clone().into_bytes());
    earlier.add(jsr_record::encode(
        &jsr_record::Key {
            fingerprint: FP,
            kind: "composed",
            form: 2,
            given: &<[u8; 32]>::from(Sha256::digest(&sources)),
            maker: maker.as_bytes(),
            bounds: one.bounds,
        },
        &parts_of(&parts),
    )?);
    assert!(!check(&earlier, &saved)?);
    // The failed page still carries its old text after a second route
    // change with another permanent failure of the same pixels.
    for _ in 0..3 {
        run(&mut mem, &drawer, Mode::HangAbove(1), &personal(Heavy))?;
    }
    let text = mem.served_text();
    assert!(text.contains("word1") && text.contains("earlier"), "{text}");
    Ok(())
}

#[test]
fn returning_during_a_partial_switch_is_also_a_new_reading() -> Result<()> {
    use crate::Route::*;
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(2, "")], &log);
    run_routed(&mut mem, &drawer, Mode::Normal, &personal(Cheap))?;
    let old = mem.served_bytes();
    run(&mut mem, &drawer, Mode::HangAbove(1), &personal(Heavy))?;
    assert_eq!(mem.served_bytes(), old);
    log.borrow_mut().clear();
    run_routed(&mut mem, &drawer, Mode::Normal, &personal(Cheap))?;
    assert_eq!(count(&log, |e| matches!(e, Event::Cheap(_))), 2);
    Ok(())
}

#[test]
fn a_personal_page_timeout_does_not_hold_the_next_page() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1", "2"], &log);
    let drawer = Script::new(&[Draw::Pixels(2, ""), Draw::Pixels(1, "")], &log);
    run(
        &mut mem,
        &drawer,
        Mode::HangAbove(1),
        &personal(crate::Route::Heavy),
    )?;
    assert_eq!(recognitions(&log), [2, 1]);
    assert_eq!(mem.coverage.waiting, 1);
    assert_eq!(mem.coverage.recognized, 1);
    assert_eq!(mem.coverage.reasons["recognition time-out"], 1);
    Ok(())
}

#[test]
fn personal_readers_recycle_only_between_confirmed_pages() -> Result<()> {
    for large in [false, true] {
        let log = Log::default();
        let mut mem = Mem::new(
            "picture",
            &["1", "2", "3", "4", "5", "6", "7", "8", "9"],
            &log,
        );
        let draws: Vec<_> = (1..=9).map(|p| Draw::Pixels(p, "")).collect();
        let mut options = personal(crate::Route::Heavy);
        if large {
            options.bounds.pixels = 80;
        }
        run(&mut mem, &Script::new(&draws, &log), Mode::Normal, &options)?;
        assert_eq!(mem.coverage.recognized, 9);
        let starts = count(&log, |e| *e == Event::Start);
        assert_eq!(starts, if large { 9 } else { 3 });
        assert_eq!(count(&log, |e| *e == Event::Finish), starts);
        assert_eq!(recognitions(&log), (1..=9).collect::<Vec<_>>());
    }
    Ok(())
}

#[test]
fn switched_files_share_a_route_in_the_index_summary() -> Result<()> {
    use crate::Route::*;
    let mut makers = std::collections::BTreeSet::new();
    for fill in [1, 2, 6] {
        let log = Log::default();
        let mut mem = Mem::new("picture", &["1"], &log);
        let drawer = Script::new(&[Draw::Pixels(fill, "")], &log);
        run(&mut mem, &drawer, Mode::Normal, &personal(Heavy))?;
        run_routed(&mut mem, &drawer, Mode::Normal, &personal(Cheap))?;
        makers.insert(served_record(&mem).0.maker.model);
    }
    assert_eq!(makers.len(), 1);
    Ok(())
}

#[test]
fn separate_native_words_from_recognition_before_cutting() -> Result<()> {
    for (prefix, join) in [("雪", "\n"), ("雪\n", ""), ("雪 ", "")] {
        let log = Log::default();
        let reader = reader_bytes(
            "pdf",
            BTreeMap::from([
                ("outcome".into(), b"full".to_vec()),
                ("text".into(), format!("{prefix}fin").into_bytes()),
                (
                    "marks".into(),
                    format!("0 page 1\n{} page 2\n", prefix.len()).into_bytes(),
                ),
                ("to-recognize".into(), b"2\n".to_vec()),
            ]),
        );
        let mut mem = Mem::with_reader("pdf", reader.clone(), &log);
        pages(&mut mem, "full", &program())?;
        let mut limits = program();
        for (limit, expected, outcome) in [
            (100, format!("{prefix}{join}é 雪\nfin"), "full"),
            (3, format!("{prefix}{join}é"), "cut chars"),
        ] {
            limits.chars = limit;
            let bytes = compose(&mem, &reader, &["2"], "render 1", &limits);
            let r = Record::read(&bytes, bytes.len(), None)?;
            r.validate().unwrap();
            assert_eq!(text(&r, "text")?, expected);
            assert_eq!(text(&r, "outcome")?, outcome);
            assert_eq!(text(&r, "marks")?, "0 page 1\n4 page 2\n");
        }
    }
    Ok(())
}

/// A text composed before the separating line break, as an index made earlier holds it: made
/// again from the kept pages, nothing drawn or recognised, and then left alone. So too when it
/// covers some of the listed pages only (the default reading) and the run asks for another
/// reading it cannot give.
#[test]
fn a_text_joined_by_an_earlier_version_is_composed_again_from_kept_pages() -> Result<()> {
    for (listed, modes) in [
        (
            "2\n",
            vec![(Mode::Normal, bare()), (Mode::Normal, options())],
        ),
        (
            "2\n3\n",
            vec![
                (Mode::Normal, bare()),
                (Mode::Unavailable, options()),
                (Mode::Unavailable, routed(crate::Route::Cheap)),
            ],
        ),
    ] {
        for (mode, asked) in modes {
            let log = Log::default();
            let reader = |pages: &str| {
                reader_bytes(
                    "pdf",
                    BTreeMap::from([
                        ("outcome".into(), b"full".to_vec()),
                        ("text".into(), b"ends in bananas\nfew typed words".to_vec()),
                        ("marks".into(), b"0 page 1\n15 page 2\n15 page 3\n".to_vec()),
                        ("to-recognize".into(), pages.as_bytes().to_vec()),
                    ]),
                )
            };
            let mut mem = Mem::with_reader("pdf", reader("2\n"), &log);
            let drawer = Script::new(
                &[Draw::Over, Draw::Pixels(2, ""), Draw::Pixels(3, "")],
                &log,
            );
            run(&mut mem, &drawer, Mode::Normal, &options())?;
            let new = mem.served_bytes();
            assert!(mem.served_text().starts_with("ends in bananas\n"));
            // The same record as version 1 wrote it, in an index that lists these pages.
            let r = Record::read(&new, new.len(), None)?;
            let c = r.composition().unwrap().unwrap();
            let mut maker = c.maker.clone();
            maker.compose = "1".into();
            let mut parts: BTreeMap<String, Vec<u8>> = r
                .parts
                .iter()
                .map(|p| (p.name.to_owned(), p.bytes.to_vec()))
                .collect();
            let joined = mem.served_text().replacen("bananas\n", "bananas", 1);
            let text = mem.served_text();
            parts.insert("text".into(), joined.clone().into_bytes());
            parts.insert(
                "marks".into(),
                format!(
                    "0 page 1\n15 page 2\n{} page 3\n",
                    joined.len() - "\nfew typed words".len()
                )
                .into_bytes(),
            );
            parts.insert("to-recognize".into(), listed.as_bytes().to_vec());
            let old = maker.encode(FP, c.chars, &c.sources, &parts).unwrap();
            assert!(jsr_record::needs_recomposition(&key_of(&old)));
            assert!(!jsr_record::needs_recomposition(&key_of(&new)));
            let listing = reader(listed);
            mem.kept.remove(&key_of(&new));
            mem.kept.insert(key_of(&listing), listing);
            mem.kept.insert(key_of(&old), old.clone());
            mem.served = Some(key_of(&old));
            assert!(check(&mem, &Record::read(&old, old.len(), None)?)?);
            assert_eq!(mem.served_text(), joined);
            let events = log.borrow().len();
            for _ in 0..2 {
                run(&mut mem, &drawer, mode, &asked)?;
                assert_eq!(mem.served_text(), text);
                let served = mem.served_bytes();
                assert!(check(&mem, &Record::read(&served, served.len(), None)?)?);
            }
            assert_eq!(
                count(&log, |e| matches!(e, Event::Draw(_) | Event::Recognize(_))),
                2,
                "{:?}",
                &log.borrow()[events..]
            );
            // A run that reads the pages another way serves its own text in the same go.
            mem.kept.retain(|key, _| *key != key_of(&new));
            mem.served = Some(key_of(&old));
            run_routed(&mut mem, &drawer, mode, &routed(crate::Route::Cheap))?;
            let read = mem.served_text();
            assert!(
                read.starts_with("ends in bananas\n") && read != text,
                "{read}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_text_read_across_columns_is_set_again_from_kept_pages() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Pixels(1, "")], &log);
    run(&mut mem, &drawer, Mode::Columns, &options())?;
    let down = "first\nsecond\nthird\nagreement\nfifth\nsixth\nseventh\n";
    assert_eq!(mem.served_text(), down);
    // The same page as the version before wrote it.
    let new = mem.served_bytes();
    let r = Record::read(&new, new.len(), None)?;
    let c = r.composition().unwrap().unwrap();
    let mut maker = c.maker.clone();
    maker.compose = "2-lf".into();
    let across: String = columns().iter().map(|l| l.text.clone() + "\n").collect();
    let mut parts: BTreeMap<String, Vec<u8>> = r
        .parts
        .iter()
        .map(|p| (p.name.to_owned(), p.bytes.to_vec()))
        .collect();
    parts.insert("text".into(), across.clone().into_bytes());
    let old = maker.encode(FP, c.chars, &c.sources, &parts).unwrap();
    assert!(check(&mem, &Record::read(&old, old.len(), None)?)?);
    mem.kept.remove(&key_of(&new));
    mem.kept.insert(key_of(&old), old.clone());
    mem.served = Some(key_of(&old));
    assert_eq!(mem.served_text(), across);
    let events = log.borrow().len();
    for _ in 0..2 {
        run(&mut mem, &drawer, Mode::Unavailable, &bare())?;
        assert_eq!(mem.served_text(), down);
    }
    let served = mem.served_bytes();
    assert!(check(&mem, &Record::read(&served, served.len(), None)?)?);
    let again = |e: &Event| matches!(e, Event::Draw(_) | Event::Recognize(_));
    assert!(!log.borrow()[events..].iter().any(again));
    // What shows the page has its lines in the same order.
    let mut kept = |key: &[u8]| mem.kept.get(key).cloned();
    let lines = crate::page_mark::read_lines(
        &Record::read(&served, served.len(), None)?,
        "picture",
        1000,
        &mut kept,
    );
    let said: Vec<_> = lines[&1]
        .iter()
        .map(|l| (l.text.as_str(), l.goes_on))
        .collect();
    assert_eq!(said[3..5], [("agree-", false), ("ment", true)]);
    assert_eq!(said.iter().filter(|l| l.1).count(), 1);
    assert_eq!(lines[&1][4].rect, [300, 0, 550, 20]);
    Ok(())
}

#[test]
fn a_cheap_text_of_earlier_steps_is_read_again() {
    let edition = |m: &str| m.replacen(";program=", "-rab12;program=", 1);
    let earlier = CHEAP.replacen("tesseract 3;", "tesseract 2;", 1);
    assert!(crate::Route::Cheap.serves(CHEAP, Some("eng")));
    assert!(crate::Route::Cheap.serves(&edition(CHEAP), Some("eng")));
    assert!(!crate::Route::Cheap.serves(&earlier, Some("eng")));
    assert!(!crate::Route::Cheap.serves(&edition(&earlier), Some("eng")));
    assert!(!crate::Route::Cheap.serves(CHEAP, Some("deu")));
}

#[test]
fn an_own_text_from_before_the_further_readers_is_read_again() {
    let now = scan_model::maker();
    // As written up to 25 December 2026.
    let (first, _) = now.split_once(";recognize=").unwrap_or_default();
    let earlier = format!("{first};recognize=1;setting-min-confidence=00000000");
    // With the Cyrillic reader and no Korean one yet.
    let second = now.replacen(";recognize=3;", ";recognize=2;", 1);
    assert!(!crate::Route::Heavy.serves(&second, None));
    assert!(crate::earlier_steps(&second));
    assert!(crate::Route::Heavy.serves(&now, None));
    assert!(!crate::earlier_steps(&now));
    let edition = |m: &str| m.replacen(";setting-", "-rab12;setting-", 1);
    assert!(crate::Route::Heavy.serves(&edition(&now), None));
    assert!(!crate::Route::Heavy.serves(&edition(&earlier), None));
    assert!(!crate::Route::Heavy.serves(&earlier, None));
    assert!(crate::earlier_steps(&earlier));
    assert!(!crate::Route::Heavy.serves(CHEAP, Some("eng")));
}

#[path = "photo_pages_tests.rs"]
mod photo_pages;

#[path = "late_tests.rs"]
mod late;
