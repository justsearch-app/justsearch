use crate::{Result, damage};
use jsr_meaning::{Coverage, LastTry, State};
pub use jsr_record::lower_hex as hex;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Encoder(pub Vec<u8>);
impl Encoder {
    pub fn n(&mut self, n: u64) {
        self.0.extend(n.to_le_bytes());
    }
    pub fn time(&mut self, n: i128) {
        self.0.extend(n.to_le_bytes());
    }
    pub fn b(&mut self, b: &[u8]) {
        self.n(b.len() as u64);
        self.0.extend(b);
    }
    pub fn s(&mut self, s: &str) {
        self.b(s.as_bytes());
    }
}
pub struct Decoder<'a>(pub &'a [u8]);
impl<'a> Decoder<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let b = self
            .0
            .get(..n)
            .ok_or_else(|| damage("short engine metadata"))?;
        self.0 = &self.0[n..];
        Ok(b)
    }
    pub fn n(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| damage("integer"))?,
        ))
    }
    pub fn time(&mut self) -> Result<i128> {
        Ok(i128::from_le_bytes(
            self.take(16)?.try_into().map_err(|_| damage("time"))?,
        ))
    }
    pub fn b(&mut self) -> Result<Vec<u8>> {
        let n = usize::try_from(self.n()?).map_err(|_| damage("length"))?;
        Ok(self.take(n)?.to_vec())
    }
    pub fn s(&mut self) -> Result<String> {
        String::from_utf8(self.b()?).map_err(|_| damage("metadata string"))
    }
    fn cut(&mut self) -> Result<u32> {
        u32::try_from(self.n()?).map_err(|_| damage("meaning cut version"))
    }
    fn flag(&mut self) -> Result<bool> {
        match self.n()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(damage("meaning state flag")),
        }
    }
    pub fn done(&self) -> Result<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(damage("extra metadata"))
        }
    }
}
#[derive(Clone, Debug)]
pub struct Folder {
    pub id: u64,
    pub path: Vec<u8>,
    pub seen: bool,
    pub complete: bool,
}
impl Folder {
    pub fn key(&self) -> Vec<u8> {
        let mut k = vec![b'f'];
        k.extend(self.id.to_be_bytes());
        k
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        e.n(self.id);
        e.b(&self.path);
        e.n(u64::from(self.seen));
        e.n(u64::from(self.complete));
        e.0
    }
    pub fn decode(b: &[u8]) -> Result<Self> {
        let mut d = Decoder(b);
        let f = Self {
            id: d.n()?,
            path: d.b()?,
            seen: d.n()? != 0,
            complete: d.n()? != 0,
        };
        d.done()?;
        Ok(f)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Served {
    pub size: u64,
    pub mtime: i128,
    pub fingerprint: Vec<u8>,
    pub record: Vec<u8>,
    pub lengths: [u64; 2],
    pub meaning: Option<State>,
    pub meaning_last_try: Option<LastTry>,
}
impl Served {
    pub(crate) fn meaning_version(&self) -> Result<jsr_meaning::Version> {
        Ok(jsr_meaning::Version {
            fingerprint: self
                .fingerprint
                .as_slice()
                .try_into()
                .map_err(|_| damage("served fingerprint width"))?,
            record: self.record.clone(),
        })
    }
}
pub const OFFLINE: &str = "not on this machine";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The uncomposed reader record; independent of the last complete served text.
    pub reader_record: Vec<u8>,
    pub recognition: Recognition,
    pub size: u64,
    pub mtime: i128,
    pub kind: String,
    pub outcome: String,
    pub seen: bool,
    pub again: bool,
    /// Readings of this content that ran out of time.
    pub tries: u64,
    /// Readings of this content whose helper died.
    pub deaths: u64,
    pub attempt: String,
    pub attempted_fingerprint: Vec<u8>,
    pub served: Option<Served>,
    /// The index commit number reserved at the start of the run that began this wait.
    pub waiting_since: u64,
}
impl Place {
    /// Whether its text, not only its name, has a word to find.
    pub(crate) fn worded(&self) -> bool {
        self.served.as_ref().is_some_and(|s| s.lengths[1] > 0)
    }
    /// No run has opened the file as it is now: it is new, changed, or another one came to its name.
    pub(crate) fn unopened(&self) -> bool {
        self.served.is_none() && self.attempted_fingerprint.is_empty()
            || self.outcome == "waiting"
            || self.outcome.starts_with("unopened ")
            || self.outcome == crate::decide::FINGERPRINT_TIMEOUT
    }
    /// What is served is an earlier version: the file as it is now was not read yet, or can't be.
    pub(crate) fn serves_earlier(&self) -> Option<&Served> {
        self.served.as_ref().filter(|s| {
            (s.size, s.mtime) != (self.size, self.mtime)
                && (self.unopened() || self.attempted_fingerprint != s.fingerprint)
        })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        e.n(self.size);
        e.time(self.mtime);
        e.s(&self.kind);
        e.s(&self.outcome);
        e.n(u64::from(self.seen));
        e.n(u64::from(self.again));
        e.n(self.tries);
        e.n(self.deaths);
        e.s(&self.attempt);
        e.b(&self.attempted_fingerprint);
        e.n(u64::from(self.served.is_some()));
        if let Some(s) = &self.served {
            e.n(s.size);
            e.time(s.mtime);
            e.b(&s.fingerprint);
            e.b(&s.record);
            e.n(s.lengths[0]);
            e.n(s.lengths[1]);
        }
        // A place without pages writes neither its reader key nor its
        // recognition counts: the list stays as short as before the scans step.
        let pages = !self.reader_record.is_empty() || self.recognition != Recognition::default();
        e.n(u64::from(pages));
        if pages {
            e.b(&self.reader_record);
            self.recognition.encode(&mut e);
        }
        if let Some(s) = &self.served {
            e.n(u64::from(s.meaning.is_some()));
            if let Some(state) = &s.meaning {
                e.s(&state.maker);
                e.n(u64::from(state.cut));
                e.n(state.passages);
                e.n(state.over_limit);
                e.b(state.groups.as_flattened());
            }
            e.n(u64::from(s.meaning_last_try.is_some()));
            if let Some(last) = &s.meaning_last_try {
                e.s(&last.maker);
                e.n(u64::from(last.cut));
                e.s(&last.reason);
            }
        }
        if self.waiting_since != 0 {
            e.n(self.waiting_since);
        }
        e.0
    }
    pub fn decode(b: &[u8]) -> Result<Self> {
        let mut d = Decoder(b);
        let mut p = Self {
            reader_record: Vec::new(),
            recognition: Recognition::default(),
            size: d.n()?,
            mtime: d.time()?,
            kind: d.s()?,
            outcome: d.s()?,
            seen: d.n()? != 0,
            again: d.n()? != 0,
            tries: d.n()?,
            deaths: d.n()?,
            attempt: d.s()?,
            attempted_fingerprint: d.b()?,
            served: None,
            waiting_since: 0,
        };
        if d.n()? != 0 {
            p.served = Some(Served {
                size: d.n()?,
                mtime: d.time()?,
                fingerprint: d.b()?,
                record: d.b()?,
                lengths: [d.n()?, d.n()?],
                meaning: None,
                meaning_last_try: None,
            });
        }
        match d.n()? {
            0 => {}
            1 => {
                p.reader_record = d.b()?;
                p.recognition = Recognition::decode(&mut d)?;
            }
            _ => return Err(damage("place pages flag")),
        }
        if let Some(s) = &mut p.served {
            if d.flag()? {
                let maker = d.s()?;
                let cut = d.cut()?;
                let passages = d.n()?;
                let over_limit = d.n()?;
                let groups = d.b()?;
                let (groups, tail) = groups.as_chunks::<32>();
                if maker.is_empty()
                    || cut == 0
                    || !tail.is_empty()
                    || over_limit > passages
                    || passages.div_ceil(jsr_meaning::GROUP_SIZE as u64) != groups.len() as u64
                {
                    return Err(damage("meaning state counts or identity"));
                }
                s.meaning = Some(State {
                    maker,
                    cut,
                    passages,
                    over_limit,
                    groups: groups.to_vec(),
                });
            }
            if d.flag()? {
                let last = LastTry {
                    maker: d.s()?,
                    cut: d.cut()?,
                    reason: d.s()?,
                };
                if last.maker.is_empty()
                    || last.cut == 0
                    || last.reason.is_empty()
                    || s.meaning
                        .as_ref()
                        .is_some_and(|state| state.maker == last.maker && state.cut == last.cut)
                {
                    return Err(damage("meaning last try"));
                }
                s.meaning_last_try = Some(last);
            }
        }
        if !d.0.is_empty() {
            p.waiting_since = d.n()?;
        }
        d.done()?;
        Ok(p)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub recognition: Recognition,
    pub places: u64,
    pub documents: u64,
    pub lengths: [u64; 2],
    pub outcomes: BTreeMap<String, u64>,
    pub held_records: u64,
    pub held_bytes: u64,
    pub meaning: BTreeMap<(String, u32), Coverage>,
    /// Files whose own text has a word to find; kept in a row of its own ([`WORDED_KEY`]).
    /// None where that row is missing or an earlier program has written since.
    pub worded: Option<u64>,
}
/// The row beside the summary that counts the files with words in their text. It is no part of
/// the summary's form: an earlier program passes over it, and an index without it is as sound.
pub(crate) const WORDED_KEY: &[u8] = b"summary-worded";
impl Summary {
    /// The count, then the totals of the summary it belongs to: an earlier program renews
    /// those alone, and the count is then no longer believed.
    pub(crate) fn encode_worded(&self) -> Option<Vec<u8>> {
        let mut e = Encoder::default();
        for n in [
            self.worded?,
            self.places,
            self.documents,
            self.lengths[0],
            self.lengths[1],
        ] {
            e.n(n);
        }
        Some(e.0)
    }
    pub(crate) fn believe_worded(&mut self, row: Option<&[u8]>) {
        self.worded = row
            .and_then(|b| Some((b.get(..8)?, b.get(8..)?)))
            .and_then(|(n, _)| Some(u64::from_le_bytes(n.try_into().ok()?)))
            .filter(|n| {
                *n <= self.documents
                    && (crate::plant("worded-of-an-earlier-program")
                        || Self {
                            worded: Some(*n),
                            ..self.clone()
                        }
                        .encode_worded()
                        .as_deref()
                            == row)
            });
    }
    /// Files that a search for words can find by what is in them. A file without any text and
    /// one that could not be read have a record too, and are no such file. Without the counted
    /// row, what became of each file says it nearly: a file that failed keeps earlier words.
    pub fn findable(&self) -> u64 {
        if crate::plant("findable-counts-records") {
            return self.documents;
        }
        self.worded.unwrap_or_else(|| {
            let wordless = |outcome: &str| {
                outcome == "no-text"
                    || outcome == "died"
                    || outcome == "unknown-record"
                    || outcome.starts_with("failed ")
                    || outcome.starts_with("over ")
            };
            let without = (self.outcomes.iter())
                .filter(|(outcome, _)| wordless(outcome))
                .fold(0u64, |sum, (_, n)| sum.saturating_add(*n));
            self.documents.saturating_sub(without)
        })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::default();
        for n in [
            self.places,
            self.documents,
            self.lengths[0],
            self.lengths[1],
            self.held_records,
            self.held_bytes,
        ] {
            e.n(n);
        }
        e.n(self.outcomes.len() as u64);
        for (k, v) in &self.outcomes {
            e.s(k);
            e.n(*v);
        }
        self.recognition.encode(&mut e);
        e.n(self.meaning.len() as u64);
        for ((maker, cut), coverage) in &self.meaning {
            e.s(maker);
            e.n(u64::from(*cut));
            e.n(coverage.served);
            e.n(coverage.passages);
            e.n(coverage.over_limit_passages);
            e.n(coverage.failed_last_try.len() as u64);
            for (reason, count) in &coverage.failed_last_try {
                e.s(reason);
                e.n(*count);
            }
        }
        e.0
    }
    pub fn decode(b: &[u8]) -> Result<Self> {
        let mut d = Decoder(b);
        let mut s = Self {
            recognition: Recognition::default(),
            places: d.n()?,
            documents: d.n()?,
            lengths: [d.n()?, d.n()?],
            held_records: d.n()?,
            held_bytes: d.n()?,
            meaning: BTreeMap::new(),
            outcomes: BTreeMap::new(),
            worded: None,
        };
        let n = d.n()?;
        if n > d.0.len() as u64 / 16 {
            return Err(damage("outcome count"));
        }
        for _ in 0..n {
            s.outcomes.insert(d.s()?, d.n()?);
        }
        s.recognition = Recognition::decode(&mut d)?;
        let n = d.n()?;
        if n > d.0.len() as u64 / 48 {
            return Err(damage("meaning summary count"));
        }
        for _ in 0..n {
            let maker = d.s()?;
            let cut = d.cut()?;
            let mut coverage = Coverage {
                served: d.n()?,
                passages: d.n()?,
                over_limit_passages: d.n()?,
                ..Coverage::default()
            };
            let n = d.n()?;
            if n > d.0.len() as u64 / 16 {
                return Err(damage("meaning reasons count"));
            }
            let mut failed = 0u64;
            for _ in 0..n {
                let reason = d.s()?;
                let count = d.n()?;
                if count == 0
                    || reason.is_empty()
                    || coverage.failed_last_try.insert(reason, count).is_some()
                {
                    return Err(damage("meaning reason count"));
                }
                adjust(&mut failed, count, true)?;
            }
            if maker.is_empty()
                || cut == 0
                || coverage.served > s.documents
                || failed > s.documents - coverage.served
                || coverage.over_limit_passages > coverage.passages
                || (coverage.served == 0 && (coverage.passages != 0 || failed == 0))
                || s.meaning.insert((maker, cut), coverage).is_some()
            {
                return Err(damage("meaning summary counts"));
            }
        }
        d.done()?;
        // These are disjoint place sets, encoded in separate legacy-compatible cut buckets.
        // Never allow an overflowing or impossible combined count to look like useful coverage.
        let maker = jsr_meaning::MAKER.to_owned();
        if let Some(prefix) = s.meaning.get(&(maker.clone(), jsr_meaning::prefix_cut())) {
            let complete = s.meaning.get(&(maker, jsr_meaning::cut_version()));
            if prefix.served == 0
                || !prefix
                    .passages
                    .is_multiple_of(jsr_meaning::GROUP_SIZE as u64)
                || prefix.passages / (jsr_meaning::GROUP_SIZE as u64) < prefix.served
                || s.documents - prefix.served < complete.map_or(0, |c| c.served)
                || prefix
                    .passages
                    .checked_add(complete.map_or(0, |c| c.passages))
                    .is_none()
            {
                return Err(damage("meaning prefix summary counts"));
            }
        }
        Ok(s)
    }
    pub fn change(&mut self, old: Option<&Place>, new: Option<&Place>) -> Result<()> {
        if let Some(p) = old {
            self.recognition.change(&p.recognition, false)?;
            self.places = self
                .places
                .checked_sub(1)
                .ok_or_else(|| damage("place count"))?;
            let n = self
                .outcomes
                .get_mut(&p.outcome)
                .ok_or_else(|| damage("outcome count"))?;
            *n = n.checked_sub(1).ok_or_else(|| damage("outcome count"))?;
            if let Some(s) = &p.served {
                adjust(&mut self.documents, 1, false)?;
                for (i, n) in s.lengths.iter().enumerate() {
                    adjust(&mut self.lengths[i], *n, false)?;
                }
                self.change_meaning(s, false)?;
            }
        }
        if let Some(p) = new {
            self.recognition.change(&p.recognition, true)?;
            self.places += 1;
            *self.outcomes.entry(p.outcome.clone()).or_default() += 1;
            if let Some(s) = &p.served {
                adjust(&mut self.documents, 1, true)?;
                for (i, n) in s.lengths.iter().enumerate() {
                    adjust(&mut self.lengths[i], *n, true)?;
                }
                self.change_meaning(s, true)?;
            }
        }
        if let Some(n) = &mut self.worded {
            let of = |p: Option<&Place>| u64::from(p.is_some_and(Place::worded));
            if !crate::plant("worded-keeps-the-lost") {
                *n = n.saturating_sub(of(old));
            }
            *n += of(new);
        }
        self.outcomes.retain(|_, n| *n > 0);
        self.meaning
            .retain(|_, c| c.served != 0 || !c.failed_last_try.is_empty());
        Ok(())
    }
    fn change_meaning(&mut self, served: &Served, add: bool) -> Result<()> {
        if let Some(state) = &served.meaning {
            let c = self
                .meaning
                .entry((state.maker.clone(), state.cut))
                .or_default();
            adjust(&mut c.served, 1, add)?;
            adjust(&mut c.passages, state.passages, add)?;
            adjust(&mut c.over_limit_passages, state.over_limit, add)?;
        }
        if let Some(last) = &served.meaning_last_try {
            let c = self
                .meaning
                .entry((last.maker.clone(), last.cut))
                .or_default();
            let n = c.failed_last_try.entry(last.reason.clone()).or_default();
            adjust(n, 1, add)?;
            if *n == 0 {
                c.failed_last_try.remove(&last.reason);
            }
        }
        Ok(())
    }
    pub fn meaning_coverage(&self) -> Coverage {
        let mut c = self
            .meaning
            .get(&(jsr_meaning::MAKER.to_owned(), jsr_meaning::cut_version()))
            .or_else(|| {
                if crate::plant("personal-stale-vectors") {
                    self.meaning.values().next()
                } else {
                    None
                }
            })
            .cloned()
            .unwrap_or_default();
        if let Some(prefix) = self
            .meaning
            .get(&(jsr_meaning::MAKER.to_owned(), jsr_meaning::prefix_cut()))
        {
            c.partial = prefix.served;
            c.passages = c.passages.saturating_add(prefix.passages);
            c.over_limit_passages = c
                .over_limit_passages
                .saturating_add(prefix.over_limit_passages);
        }
        c.eligible = self.documents;
        c
    }
}

fn adjust(n: &mut u64, value: u64, add: bool) -> Result<()> {
    *n = if add {
        n.checked_add(value)
    } else {
        n.checked_sub(value)
    }
    .ok_or_else(|| damage("summary count overflow/underflow"))?;
    Ok(())
}

/// Physical pages, including copies at different places and repeated pixels in one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recognition {
    pub recognized: u64,
    pub waiting: u64,
    pub failed: u64,
    pub reasons: BTreeMap<String, u64>,
    pub served: BTreeMap<String, u64>,
    pub requested: BTreeMap<String, u64>,
}
impl Recognition {
    fn encode(&self, e: &mut Encoder) {
        for n in [self.recognized, self.waiting, self.failed] {
            e.n(n);
        }
        for map in [&self.reasons, &self.served, &self.requested] {
            e.n(map.len() as u64);
            for (s, n) in map {
                e.s(s);
                e.n(*n);
            }
        }
    }
    fn decode(d: &mut Decoder<'_>) -> Result<Self> {
        let mut r = Self {
            recognized: d.n()?,
            waiting: d.n()?,
            failed: d.n()?,
            ..Self::default()
        };
        for map in [&mut r.reasons, &mut r.served, &mut r.requested] {
            let n = d.n()?;
            if n > d.0.len() as u64 / 16 {
                return Err(damage("recognition map count"));
            }
            for _ in 0..n {
                let key = d.s()?;
                let count = d.n()?;
                if count == 0 || map.insert(key, count).is_some() {
                    return Err(damage("recognition counts"));
                }
            }
        }
        Ok(r)
    }
    fn change(&mut self, r: &Self, add: bool) -> Result<()> {
        fn change(n: &mut u64, value: u64, add: bool) -> Result<()> {
            *n = if add {
                n.checked_add(value)
            } else {
                n.checked_sub(value)
            }
            .ok_or_else(|| damage("recognition count overflow/underflow"))?;
            Ok(())
        }
        change(&mut self.recognized, r.recognized, add)?;
        change(&mut self.waiting, r.waiting, add)?;
        change(&mut self.failed, r.failed, add)?;
        for (map, other) in [
            (&mut self.reasons, &r.reasons),
            (&mut self.served, &r.served),
            (&mut self.requested, &r.requested),
        ] {
            for (s, n) in other {
                change(map.entry(s.clone()).or_default(), *n, add)?;
            }
            map.retain(|_, n| *n != 0);
        }
        Ok(())
    }
    pub fn json(&self) -> String {
        crate::json::Obj::new()
            .int("recognized", self.recognized)
            .int("waiting", self.waiting)
            .int("failed", self.failed)
            .raw("reasons", &crate::view::counts_json(&self.reasons))
            .raw("served", &crate::view::counts_json(&self.served))
            .raw("requested", &crate::view::counts_json(&self.requested))
            .finish()
    }
}
pub fn place_prefix(id: u64) -> Vec<u8> {
    let mut k = vec![b'p'];
    k.extend(id.to_be_bytes());
    k.push(0);
    k
}
pub fn place_key(id: u64, path: &[u8]) -> Vec<u8> {
    let mut k = place_prefix(id);
    k.extend(path.iter().map(|b| if *b == b'/' { 0 } else { *b }));
    k
}
pub(crate) fn code_prefix(maker: &str, cut: u32) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update((maker.len() as u64).to_le_bytes());
    hash.update(maker.as_bytes());
    hash.update(u64::from(cut).to_le_bytes());
    let mut prefix = vec![b'm'];
    prefix.extend(hash.finalize());
    prefix
}

pub(crate) fn code_key(prefix: &[u8], place: &[u8], group: usize) -> Result<Vec<u8>> {
    let group = u32::try_from(group).map_err(|_| damage("code group number"))?;
    let mut row = Vec::with_capacity(prefix.len() + place.len() - 1 + 4);
    row.extend(prefix);
    row.extend(&place[1..]);
    row.extend(group.to_be_bytes());
    Ok(row)
}

pub(crate) fn code_place(row: &[u8]) -> Result<(Vec<u8>, u32)> {
    if row.len() < 47 || row[0] != b'm' || row[41] != 0 {
        return Err(damage("malformed code row key"));
    }
    let (body, group) = row[33..]
        .split_last_chunk::<4>()
        .ok_or_else(|| damage("code group number"))?;
    let path = &body[9..];
    if path.contains(&b'/') || path.split(|&byte| byte == 0).any(<[u8]>::is_empty) {
        return Err(damage("malformed code row path"));
    }
    let mut place = Vec::with_capacity(body.len() + 1);
    place.push(b'p');
    place.extend(body);
    Ok((place, u32::from_be_bytes(*group)))
}
/// The pages row of a place (row form 3): a place whose reader record key is not empty has
/// one, with an empty value.
pub fn pages_key(place: &[u8]) -> Vec<u8> {
    let mut k = vec![b'g'];
    k.extend(place);
    k
}
fn decoded_path(key: &[u8]) -> Result<impl Iterator<Item = u8> + '_> {
    if key.len() < 10 || key[0] != b'p' {
        return Err(damage("place key"));
    }
    Ok(key[10..].iter().map(|b| if *b == 0 { b'/' } else { *b }))
}
pub fn identity(key: &[u8]) -> Result<Vec<u8>> {
    let path = decoded_path(key)?;
    let mut v = Vec::with_capacity(key.len() - 1);
    v.extend_from_slice(&key[1..9]);
    v.push(b'/');
    v.extend(path);
    Ok(v)
}
pub fn identity_key(identity: &[u8]) -> Result<Vec<u8>> {
    if identity.len() < 9 || identity[8] != b'/' {
        return Err(damage("document identity"));
    }
    let mut k = Vec::with_capacity(identity.len() + 1);
    k.push(b'p');
    k.extend_from_slice(&identity[..8]);
    k.push(0);
    k.extend(
        identity[9..]
            .iter()
            .map(|b| if *b == b'/' { 0 } else { *b }),
    );
    Ok(k)
}
pub fn path_bytes(key: &[u8]) -> Result<Vec<u8>> {
    Ok(decoded_path(key)?.collect())
}
pub fn end(prefix: &[u8]) -> Vec<u8> {
    let mut p = prefix.to_vec();
    while let Some(b) = p.pop() {
        if b < 255 {
            p.push(b + 1);
            break;
        }
    }
    p
}

#[test]
fn old_vectors_never_count_as_passages_for_a_new_question() {
    let mut snapshot = Summary {
        documents: 2,
        ..Summary::default()
    };
    let seen = Coverage {
        served: 2,
        passages: 4,
        ..Coverage::default()
    };
    snapshot.meaning.insert(
        ("previous".into(), jsr_meaning::cut_version()),
        seen.clone(),
    );
    snapshot.meaning.insert(
        (jsr_meaning::MAKER.into(), jsr_meaning::cut_version() + 1),
        seen.clone(),
    );
    assert_eq!(snapshot.meaning_coverage().passages, 0);
    assert_eq!(snapshot.meaning_coverage().waiting(), 2);
    snapshot.meaning.insert(
        (jsr_meaning::MAKER.into(), jsr_meaning::cut_version()),
        seen,
    );
    assert_eq!(snapshot.meaning_coverage().passages, 4);
}

#[test]
fn partial_coverage_counts_hits_and_still_counts_the_books_as_waiting() -> Result<()> {
    let mut snapshot = Summary {
        places: 4,
        documents: 4,
        ..Summary::default()
    };
    let make = |served, passages| Coverage {
        served,
        passages,
        ..Coverage::default()
    };
    let complete = (jsr_meaning::MAKER.to_owned(), jsr_meaning::cut_version());
    let prefix = (jsr_meaning::MAKER.to_owned(), jsr_meaning::prefix_cut());
    snapshot.meaning.insert(complete.clone(), make(1, 10));
    snapshot.meaning.insert(prefix.clone(), make(2, 192));
    let total = Summary::decode(&snapshot.encode())?.meaning_coverage();
    assert_eq!(
        (total.served, total.partial, total.passages, total.waiting()),
        (1, 2, 202, 3)
    );
    snapshot.meaning.insert(prefix.clone(), make(2, 129));
    assert!(Summary::decode(&snapshot.encode()).is_err());
    snapshot.meaning.insert(prefix, make(4, 256));
    assert!(Summary::decode(&snapshot.encode()).is_err());
    Ok(())
}
