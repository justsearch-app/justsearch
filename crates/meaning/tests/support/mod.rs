#![allow(clippy::unwrap_used, clippy::panic, reason = "test fixture assertions")]

use jsr_meaning::*;
use jsr_record::{Key, Part, Record, checksum, encode};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

pub const LIBRARY: Hash = [13; 32];

#[derive(Clone)]
struct Row {
    place: Vec<u8>,
    folder: Vec<u8>,
    path: Vec<u8>,
    version: Version,
}

#[derive(Default, Clone)]
pub struct Commit {
    pub records: BTreeMap<Vec<u8>, Vec<u8>>,
    pub states: BTreeMap<Vec<u8>, State>,
    pub tries: BTreeMap<Vec<u8>, LastTry>,
    pub codes: BTreeMap<Vec<u8>, Vec<Vec<u8>>>,
}

pub struct Memory {
    places: Vec<Row>,
    cursor: usize,
    pub kept: Commit,
    staged: Commit,
    pub snapshots: Vec<Commit>,
    pub byte_budget: usize,
    pub row_budget: usize,
    pub byte_portions: Vec<usize>,
    staged_bytes: usize,
    pub reads: Cell<usize>,
    pub visits: usize,
    pub row_fits: bool,
    pub fail_commit: Option<usize>,
    /// What each changed place held before, newest first.
    pub earlier: BTreeMap<Vec<u8>, Vec<Hash>>,
    pub earlier_asked: usize,
    pub succeeded: usize,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            places: Vec::new(),
            cursor: 0,
            kept: Commit::default(),
            staged: Commit::default(),
            snapshots: Vec::new(),
            byte_budget: 8 * 1024 * 1024,
            row_budget: MAX_ROWS,
            byte_portions: Vec::new(),
            staged_bytes: 0,
            reads: Cell::new(0),
            visits: 0,
            row_fits: true,
            fail_commit: None,
            earlier: BTreeMap::new(),
            earlier_asked: 0,
            succeeded: 0,
        }
    }
}

impl Memory {
    pub fn add(&mut self, id: &[u8], content: &[u8], text: Option<&str>) -> Version {
        self.add_at(id, b"root", id, content, text)
    }

    pub fn add_at(
        &mut self,
        id: &[u8],
        folder: &[u8],
        path: &[u8],
        content: &[u8],
        text: Option<&str>,
    ) -> Version {
        let fingerprint = checksum(content);
        let mut parts = vec![
            Part {
                name: "field-title",
                bytes: b"title not in the body",
            },
            Part {
                name: "outcome",
                bytes: if text.is_some() { b"full" } else { b"no-text" },
            },
        ];
        if let Some(text) = text {
            parts.push(Part {
                name: "text",
                bytes: text.as_bytes(),
            });
        }
        let bytes = encode(
            &Key {
                fingerprint,
                kind: "text",
                form: 1,
                given: b"",
                maker: b"txt:1",
                bounds: b"",
            },
            &parts,
        )
        .unwrap();
        let record = self.insert_record(bytes);
        let version = Version {
            fingerprint,
            record,
        };
        if let Some(row) = self.places.iter_mut().find(|row| row.place == id) {
            let before = self.earlier.entry(id.into()).or_default();
            before.insert(0, row.version.fingerprint);
            row.version = version.clone();
            self.kept.states.remove(id);
            self.kept.tries.remove(id);
            self.kept.codes.remove(id);
        } else {
            self.places.push(Row {
                place: id.into(),
                folder: folder.into(),
                path: path.into(),
                version: version.clone(),
            });
        }
        version
    }

    pub fn insert_record(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        let key = Record::read(&bytes, bytes.len(), None)
            .unwrap()
            .key
            .to_vec();
        self.kept.records.insert(key.clone(), bytes);
        key
    }

    pub fn reopen(&mut self) {
        self.staged = Commit::default();
        self.cursor = 0;
        self.staged_bytes = 0;
        self.visits = 0;
        self.reads.set(0);
    }

    pub fn earlier_groups_of(&self, content: &[u8]) -> Vec<Vec<u8>> {
        let groups = [&checksum(content), b"\x07vectors".as_slice()].concat();
        let keys = self.kept.records.keys();
        keys.filter(|key| key.starts_with(&groups))
            .cloned()
            .collect()
    }

    pub fn vector_count(&self) -> usize {
        self.kept
            .records
            .values()
            .filter(|bytes| Record::read(bytes, bytes.len(), None).unwrap().kind == "vectors")
            .count()
    }
}

impl Records for Memory {
    type Error = &'static str;

    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error> {
        self.reads.set(self.reads.get() + 1);
        Ok(self
            .staged
            .records
            .get(key)
            .or_else(|| self.kept.records.get(key))
            .cloned())
    }
}

impl Ledger for Memory {
    fn coverage(&self) -> Result<Coverage, Self::Error> {
        let mut result = Coverage {
            eligible: self.places.len() as u64,
            ..Coverage::default()
        };
        for row in &self.places {
            if let Some(state) = self.kept.states.get(&row.place).filter(|s| s.current()) {
                result.served += 1;
                result.passages += state.passages;
                result.over_limit_passages += state.over_limit;
            } else if let Some(last) = self
                .kept
                .tries
                .get(&row.place)
                .filter(|last| last.maker == MAKER && last.cut == cut_version())
            {
                *result
                    .failed_last_try
                    .entry(last.reason.clone())
                    .or_default() += 1;
            }
        }
        Ok(result)
    }

    fn next_waiting(&mut self) -> Result<Option<(Vec<u8>, Version)>, Self::Error> {
        self.visits += 1;
        while let Some(row) = self.places.get(self.cursor) {
            self.cursor += 1;
            if !self.kept.states.get(&row.place).is_some_and(State::current) {
                return Ok(Some((row.place.clone(), row.version.clone())));
            }
        }
        Ok(None)
    }

    fn group_succeeded(&mut self) -> Result<(), Self::Error> {
        self.succeeded += 1;
        Ok(())
    }

    fn earlier_groups(&mut self, place: &[u8]) -> Result<Vec<Vec<u8>>, Self::Error> {
        self.earlier_asked += 1;
        let versions = self.earlier.get(place).into_iter().flatten();
        Ok(versions
            .flat_map(|version| {
                let groups = [version, b"\x07vectors".as_slice()].concat();
                let keys = self.kept.records.keys();
                keys.filter(move |key| key.starts_with(&groups)).cloned()
            })
            .collect())
    }

    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<(), Self::Error> {
        if !self.kept.records.contains_key(key) && !self.staged.records.contains_key(key) {
            self.staged_bytes += bytes.len();
            self.staged.records.insert(key.into(), bytes);
        }
        Ok(())
    }

    fn serve(
        &mut self,
        place: &[u8],
        state: State,
        codes: &[Vec<u8>],
    ) -> Result<bool, Self::Error> {
        if self.row_fits {
            self.staged_bytes += 100 + state.groups.len() * 32;
            self.staged.states.insert(place.into(), state);
            self.staged.codes.insert(place.into(), codes.to_vec());
        }
        Ok(self.row_fits)
    }

    fn tried(&mut self, place: &[u8], last_try: LastTry) -> Result<bool, Self::Error> {
        self.staged_bytes += 100 + last_try.reason.len();
        self.staged.tries.insert(place.into(), last_try);
        Ok(true)
    }

    fn portion(&self) -> Portion {
        Portion {
            staged_bytes: self.staged_bytes,
            byte_budget: self.byte_budget,
            row_budget: self.row_budget,
        }
    }

    fn commit(&mut self) -> Result<(), Self::Error> {
        if self.fail_commit == Some(self.snapshots.len() + 1) {
            return Err("publication failed");
        }
        for place in self.staged.states.keys() {
            self.kept.tries.remove(place);
        }
        self.kept.states.append(&mut self.staged.states);
        self.kept.tries.append(&mut self.staged.tries);
        self.kept.records.append(&mut self.staged.records);
        self.kept.codes.append(&mut self.staged.codes);
        self.snapshots.push(self.kept.clone());
        self.byte_portions.push(self.staged_bytes);
        self.staged_bytes = 0;
        Ok(())
    }
}

impl CodeLedger for Memory {
    fn each_code<'a>(
        &'a self,
        maker: &str,
        cut: u32,
        allowed: Option<&BTreeSet<Vec<u8>>>,
        mut visit: impl FnMut(CodeRow<'a>) -> Result<(), Error<Self::Error>>,
    ) -> Result<(), Error<Self::Error>> {
        for (place, codes) in &self.kept.codes {
            if allowed.is_some_and(|set| !set.contains(place))
                || self
                    .kept
                    .states
                    .get(place)
                    .is_none_or(|s| s.maker != maker || s.cut != cut)
            {
                continue;
            }
            let row = self.places.iter().find(|r| r.place == *place).unwrap();
            for (group, value) in codes.iter().enumerate() {
                visit(CodeRow {
                    place: place.clone(),
                    path: row.path.clone(),
                    folder: &row.folder,
                    group: group as u32,
                    value: value.clone(),
                })?;
            }
        }
        Ok(())
    }

    fn code_place(&self, key: &[u8]) -> Result<SearchPlace, Self::Error> {
        let row = self
            .places
            .iter()
            .find(|row| row.place == key)
            .ok_or("test place")?;
        Ok(SearchPlace {
            id: row.place.clone(),
            path: row.path.clone(),
            folder: row.folder.clone(),
            version: row.version.clone(),
            state: self.kept.states.get(key).ok_or("test state")?.clone(),
        })
    }

    fn current_passages(&self) -> u64 {
        self.kept
            .states
            .values()
            .filter(|s| s.current())
            .map(|s| s.passages)
            .sum()
    }
}

impl SearchLedger for Memory {
    fn each_place(
        &self,
        mut visit: impl FnMut(SearchPlace) -> Result<(), Error<Self::Error>>,
    ) -> Result<(), Error<Self::Error>> {
        for row in &self.places {
            if let Some(state) = self.kept.states.get(&row.place) {
                visit(SearchPlace {
                    id: row.place.clone(),
                    folder: row.folder.clone(),
                    path: row.path.clone(),
                    version: row.version.clone(),
                    state: state.clone(),
                })?;
            }
        }
        Ok(())
    }
}

pub fn text_for(labels: &[String]) -> String {
    labels
        .iter()
        .map(|label| vec![label.as_str(); 200].join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn distinct(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("d{i:03}")).collect()
}

pub fn unit(axis: usize, sign: f32) -> [f32; DIMENSIONS] {
    let mut row = [0.0; DIMENSIONS];
    row[axis] = sign;
    row
}

#[derive(Clone, Copy)]
pub enum Fault {
    Response(&'static str),
    Exchange(ExchangeErrorKind),
}
#[derive(Clone, Copy)]
pub enum ExchangeErrorKind {
    Died,
    Timeout,
    Partial,
    Oversize,
    Extra,
}

pub struct Plan {
    pub faults: BTreeMap<u64, Fault>,
    pub ready: Option<Vec<u8>>,
    pub launch_error: Option<LaunchError>,
    pub closing: Closing,
    pub fail_text: Option<fn(&str) -> bool>,
    pub after_confirm: bool,
    pub vector: fn(&str) -> Vector,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            faults: BTreeMap::new(),
            ready: None,
            launch_error: None,
            closing: Closing::Clean,
            fail_text: None,
            after_confirm: false,
            vector: scripted_vector,
        }
    }
}

pub fn scripted_vector(text: &str) -> Vector {
    let numbers = if text.starts_with("best") {
        unit(0, 1.0)
    } else if text.starts_with("negative") {
        unit(0, -1.0)
    } else {
        unit(1, 1.0)
    };
    Vector {
        numbers,
        tokens: if text.starts_with("best") { 513 } else { 7 },
    }
}

#[derive(Debug, Default)]
pub struct Journal {
    pub starts: u64,
    pub requests: Vec<(u64, u64, Vec<String>)>,
    pub ended: Vec<(u64, bool)>,
}

pub struct Script {
    pub journal: Rc<RefCell<Journal>>,
    plans: VecDeque<Plan>,
}

impl Script {
    pub fn new(plans: impl IntoIterator<Item = Plan>) -> (Self, Rc<RefCell<Journal>>) {
        let journal = Rc::new(RefCell::new(Journal::default()));
        (
            Self {
                journal: journal.clone(),
                plans: plans.into_iter().collect(),
            },
            journal,
        )
    }
}

pub fn session(
    plans: impl IntoIterator<Item = Plan>,
) -> (Session<'static, Script>, Rc<RefCell<Journal>>) {
    let (factory, journal) = Script::new(plans);
    (Session::new(factory, 4, &[LIBRARY]), journal)
}

impl Start for Script {
    type Runner = Peer;

    fn start(&mut self, threads: u32) -> Result<(Self::Runner, Vec<u8>), LaunchError> {
        let mut log = self.journal.borrow_mut();
        let mut plan = self.plans.pop_front().unwrap_or_default();
        if let Some(error) = plan.launch_error.take() {
            log.starts += u64::from(error.started);
            return Err(error);
        }
        log.starts += 1;
        let bytes = plan
            .ready
            .take()
            .unwrap_or_else(|| ready(MAKER, LIBRARY, LIBRARY, threads));
        Ok((
            Peer {
                id: log.starts,
                number: 0,
                late: false,
                plan,
                journal: self.journal.clone(),
            },
            bytes,
        ))
    }
}

pub fn ready(maker: &str, before: Hash, after: Hash, threads: u32) -> Vec<u8> {
    let mut bytes = vec![0];
    for field in [maker, "onnxruntime 1.31.1"] {
        bytes.extend((field.len() as u32).to_le_bytes());
        bytes.extend(field.as_bytes());
    }
    bytes.extend(before);
    bytes.extend(after);
    bytes.extend(threads.to_le_bytes());
    bytes
}

pub struct Peer {
    id: u64,
    number: u64,
    late: bool,
    plan: Plan,
    journal: Rc<RefCell<Journal>>,
}

impl Transport for Peer {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, ExchangeError> {
        self.number += 1;
        assert_eq!(&request[..4], b"EMRQ");
        assert_eq!(
            u64::from_le_bytes(request[4..12].try_into().unwrap()),
            self.number
        );
        let count = u32::from_le_bytes(request[12..16].try_into().unwrap());
        assert!(count <= 16);
        let mut rest = &request[16..];
        let mut texts = Vec::new();
        for _ in 0..count {
            let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            assert!((1..=4096).contains(&size));
            texts.push(std::str::from_utf8(&rest[4..4 + size]).unwrap().to_owned());
            rest = &rest[4 + size..];
        }
        assert!(rest.is_empty());
        self.journal
            .borrow_mut()
            .requests
            .push((self.id, self.number, texts.clone()));
        if self.late {
            return Err(ExchangeError::Extra);
        }
        if self
            .plan
            .fail_text
            .is_some_and(|fail| texts.iter().any(|text| fail(text)))
        {
            return Err(ExchangeError::Died);
        }
        let fault = match self.plan.faults.remove(&self.number) {
            Some(Fault::Response(fault)) => fault,
            Some(Fault::Exchange(error)) => {
                return Err(match error {
                    ExchangeErrorKind::Died => ExchangeError::Died,
                    ExchangeErrorKind::Timeout => ExchangeError::Timeout,
                    ExchangeErrorKind::Partial => ExchangeError::Partial,
                    ExchangeErrorKind::Oversize => ExchangeError::Oversize,
                    ExchangeErrorKind::Extra => ExchangeError::Extra,
                });
            }
            None => "",
        };
        if count == 0 && self.plan.after_confirm {
            self.late = true;
        }
        if fault == "refused" {
            let mut answer = vec![3];
            answer.extend(self.number.to_le_bytes());
            answer.extend(b"request refused");
            return Ok(answer);
        }
        let mut answer = vec![if fault == "kind" { 0 } else { 2 }];
        answer.extend((self.number + u64::from(fault == "number")).to_le_bytes());
        answer.extend((count + u32::from(fault == "count")).to_le_bytes());
        for (index, text) in texts.iter().enumerate() {
            let Vector {
                mut numbers,
                mut tokens,
            } = (self.plan.vector)(text);
            let mut width = DIMENSIONS;
            if index == 0 {
                match fault {
                    "length" => width -= 1,
                    "nan" => numbers[0] = f32::NAN,
                    "inf" => numbers[0] = f32::INFINITY,
                    "norm" => numbers = [0.0; DIMENSIONS],
                    "token-low" => tokens = 1,
                    "token-high" => tokens = MAX_TOKENS + 1,
                    _ => {}
                }
            }
            answer.extend(tokens.to_le_bytes());
            answer.extend((width as u32).to_le_bytes());
            for value in &numbers[..width] {
                answer.extend(value.to_le_bytes());
            }
        }
        if fault == "trailing" {
            answer.push(0);
        }
        Ok(answer)
    }

    fn end(self, abort: bool) -> Closing {
        self.journal.borrow_mut().ended.push((self.id, abort));
        self.plan.closing
    }
}
