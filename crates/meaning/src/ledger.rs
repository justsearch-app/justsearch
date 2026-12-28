use crate::{
    DIMENSIONS, Error, MAKER, MAX_TOKENS, Passage, TOKEN_LIMIT, cut, cut_version, damage, plant,
};
use jsr_record::{Key, Record, Vectors, checksum, encode};
use std::collections::BTreeMap;

pub type Hash = [u8; 32];
pub const GROUP_SIZE: usize = 64;

pub struct Group {
    pub passages: Vec<Passage>,
    pub sources: Vec<Hash>,
    pub given: Hash,
}

pub(crate) fn take_group(cut: &mut impl Iterator<Item = Passage>, size: usize) -> Option<Group> {
    let passages: Vec<_> = cut.take(size).collect();
    if passages.is_empty() {
        return None;
    }
    let sources: Vec<_> = passages.iter().map(|p| p.hash).collect();
    let given = checksum(sources.as_flattened());
    Some(Group {
        passages,
        sources,
        given,
    })
}

/// The group boundaries depend only on the text and the installed cut.
pub fn groups(text: &str) -> impl Iterator<Item = Group> {
    let mut passages = cut(text);
    std::iter::from_fn(move || take_group(&mut passages, GROUP_SIZE))
}

/// The record key at which a group of this maker is addressed.
pub fn group_key(fingerprint: Hash, given: Hash) -> Result<Vec<u8>, jsr_record::Damage> {
    group_key_for(fingerprint, given, MAKER)
}

pub fn group_key_for(
    fingerprint: Hash,
    given: Hash,
    maker: &str,
) -> Result<Vec<u8>, jsr_record::Damage> {
    let encoded = encode(
        &Key {
            fingerprint,
            kind: "vectors",
            form: 1,
            given: &given,
            maker: maker.as_bytes(),
            bounds: b"",
        },
        &[],
    )?;
    // With no parts, the key spans the bytes between the length and checksum.
    Ok(encoded[8..encoded.len() - 32].to_vec())
}

pub trait Records {
    type Error;

    /// Exact record bytes at this key. A writable ledger reads staged before kept.
    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub fingerprint: Hash,
    pub record: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub maker: String,
    pub cut: u32,
    pub passages: u64,
    pub over_limit: u64,
    pub groups: Vec<Hash>,
}

/// A prefix of today's cut has the same contiguous groups and vector keys as a full
/// state. Its distinct cut identity keeps old binaries from serving it as complete.
pub fn prefix_cut() -> u32 {
    cut_version() | (1 << 31)
}

impl State {
    pub fn current(&self) -> bool {
        self.complete() || self.prefix()
    }

    pub fn prefix(&self) -> bool {
        self.maker == MAKER && self.cut == prefix_cut()
    }

    pub fn complete(&self) -> bool {
        self.maker == MAKER && self.cut == cut_version()
    }

    pub(crate) fn check_counts<E>(&self) -> Result<(), Error<E>> {
        if (self.prefix()
            && (self.groups.is_empty() || !self.passages.is_multiple_of(GROUP_SIZE as u64)))
            || self.over_limit > self.passages
            || self.passages.div_ceil(GROUP_SIZE as u64) != self.groups.len() as u64
        {
            return Err(damage("meaning state counts disagree"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastTry {
    pub maker: String,
    pub cut: u32,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub eligible: u64,
    /// Fully prepared places, including texts with no passages.
    pub served: u64,
    /// Waiting places that already serve a confirmed prefix (included in waiting, not served).
    pub partial: u64,
    pub passages: u64,
    pub over_limit_passages: u64,
    pub failed_last_try: BTreeMap<String, u64>,
}

impl Coverage {
    pub fn waiting(&self) -> u64 {
        self.eligible.saturating_sub(self.served)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Portion {
    pub staged_bytes: usize,
    pub byte_budget: usize,
    pub row_budget: usize,
}

pub trait Ledger: Records {
    /// Counts for this maker and cut from the maintained summary row.
    fn coverage(&self) -> Result<Coverage, Self::Error>;

    /// Each eligible place without a current state, once, in list order. The traversal
    /// continues across commits. A fresh run builds a fresh traversal.
    fn next_waiting(&mut self) -> Result<Option<(Vec<u8>, Version)>, Self::Error>;

    /// A bounded personal run can publish its first useful groups across many books.
    fn spread_prefixes(&self) -> bool {
        false
    }

    /// On a carry-only turn, publish a new or longer contiguous beginning from retained groups.
    fn carry_prefixes(&self) -> bool {
        false
    }

    /// The prefix on the place most recently returned by next_waiting. No extra point lookup.
    fn listed_prefix(&self, _place: &[u8]) -> usize {
        0
    }

    /// Whether this listed place belongs to the contiguous preferred folder at the
    /// start of a priority turn. Ordinary turns return false even for that folder.
    fn listed_preferred(&self, _place: &[u8]) -> bool {
        false
    }

    /// The next group of this exact state is proved absent. An unavailable
    /// runner cannot help, so check that it starts before reopening the text.
    fn blocked_before_text(&self, _place: &[u8], _version: &Version) -> Result<bool, Self::Error> {
        Ok(false)
    }

    /// Keys of vector groups that may hold passages of this place as it was before, newest
    /// version first. Only asked for where a group is missing. A key that leads nowhere any
    /// more costs a request to the model and nothing else.
    fn earlier_groups(&mut self, _place: &[u8]) -> Result<Vec<Vec<u8>>, Self::Error> {
        Ok(Vec::new())
    }

    fn interrupted(&self) -> bool {
        false
    }

    fn group_succeeded(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// A caller may continue with another place or stop without charging this try.
    fn group_failed(&mut self, _reason: &str) -> Result<Option<bool>, Self::Error> {
        Ok(None)
    }

    fn retry_group(&self) -> bool {
        true
    }

    /// Stage a confirmed record absent at this key, charging its bytes to the portion.
    fn keep(&mut self, key: &[u8], bytes: Vec<u8>) -> Result<(), Self::Error>;

    /// Stage the place's state, clearing last try and charging the row and its associated
    /// writes. Return false with the transaction untouched if the row exceeds the item bound.
    fn serve(&mut self, place: &[u8], state: State, codes: &[Vec<u8>])
    -> Result<bool, Self::Error>;

    /// Publish the verified prefix and the exact group immediately after it, together.
    /// A ledger without a use for the continuation needs only the ordinary state.
    fn serve_prefix(
        &mut self,
        place: &[u8],
        state: State,
        codes: &[Vec<u8>],
        _next: Hash,
    ) -> Result<bool, Self::Error> {
        self.serve(place, state, codes)
    }

    /// Stage a last try beside the place's served version and charge the row's writes.
    /// Return false if the note cannot be admitted.
    fn tried(&mut self, place: &[u8], last_try: LastTry) -> Result<bool, Self::Error>;

    fn portion(&self) -> Portion;
    fn commit(&mut self) -> Result<(), Self::Error>;
}

pub struct SearchPlace {
    pub id: Vec<u8>,
    pub path: Vec<u8>,
    pub folder: Vec<u8>,
    pub version: Version,
    pub state: State,
}

pub trait SearchLedger: Records {
    /// Visit served versions with meaning states in a single pinned commit. Each native
    /// folder path and relative path pair identifies one place.
    fn each_place(
        &self,
        visit: impl FnMut(SearchPlace) -> Result<(), Error<Self::Error>>,
    ) -> Result<(), Error<Self::Error>>;
}

pub struct CodeRow<'a> {
    pub place: Vec<u8>,
    pub path: Vec<u8>,
    pub folder: &'a [u8],
    pub group: u32,
    pub value: Vec<u8>,
}

pub trait CodeLedger: SearchLedger {
    /// Walk one maker and cut in key order, skipping places outside the allowed set.
    fn each_code<'a>(
        &'a self,
        maker: &str,
        cut: u32,
        allowed: Option<&std::collections::BTreeSet<Vec<u8>>>,
        visit: impl FnMut(CodeRow<'a>) -> Result<(), Error<Self::Error>>,
    ) -> Result<(), Error<Self::Error>>;

    fn code_place(&self, key: &[u8]) -> Result<SearchPlace, Self::Error>;
    /// If known, rule out a second code range for filtered searches of fully prepared indexes.
    fn has_prefix_codes(&self) -> bool {
        true
    }
    fn current_passages(&self) -> u64;
}

fn checked_record<'a>(bytes: &'a [u8], key: &[u8]) -> Result<Record<'a>, jsr_record::Damage> {
    let record = Record::read(bytes, bytes.len(), Some(key))?;
    if record.bytes.len() != bytes.len() {
        return Err(jsr_record::Damage("record has trailing bytes"));
    }
    Ok(record)
}

pub(crate) fn text_record<'a, E>(bytes: &'a [u8], version: &Version) -> Result<&'a str, Error<E>> {
    let record = checked_record(bytes, &version.record).map_err(Error::Damage)?;
    if record.fingerprint != version.fingerprint {
        return Err(damage("served text fingerprint disagrees"));
    }
    #[cfg(feature = "planted")]
    if plant("meaning-vectors-as-text") && record.kind == "vectors" {
        return Ok(record
            .parts
            .iter()
            .find(|part| part.name == "text")
            .and_then(|part| std::str::from_utf8(part.bytes).ok())
            .unwrap_or(""));
    }
    if !record.known() {
        return Err(damage("served record is not a known text record"));
    }
    record
        .text()
        .map(|text| text.unwrap_or(""))
        .map_err(|e| damage(e.0))
}

pub(crate) fn required<L: Records>(ledger: &L, key: &[u8]) -> Result<Vec<u8>, Error<L::Error>> {
    ledger
        .bytes(key)
        .map_err(Error::Ledger)?
        .ok_or_else(|| damage("meaning record is missing"))
}

/// Validate a fetched vector record against its address and the current maker.
pub fn read_vectors<'a>(bytes: &'a [u8], key: &[u8]) -> Result<Vectors<'a>, jsr_record::Damage> {
    let record = checked_record(bytes, key)?;
    let vectors = record
        .vectors()
        .map_err(|e| jsr_record::Damage(e.0))?
        .ok_or(jsr_record::Damage("meaning record is not vectors form 1"))?;
    if vectors.maker != MAKER
        || (vectors.numbers != DIMENSIONS as u32 && !plant("meaning-check-number-count-unchecked"))
        || vectors.tokens.iter().any(|&tokens| tokens > MAX_TOKENS)
    {
        return Err(jsr_record::Damage(
            "record disagrees with the meaning maker",
        ));
    }
    Ok(vectors)
}

/// Recut a place and check its complete state, visiting its passages in order for dump.
pub fn inspect<L: Records>(
    ledger: &L,
    version: &Version,
    state: &State,
    mut visit: impl FnMut(&Passage, u32, &[f32]) -> Result<(), L::Error>,
) -> Result<(), Error<L::Error>> {
    inspect_groups(ledger, version, state, |_, group, _, rows| {
        for ((passage, &tokens), vector) in group
            .passages
            .iter()
            .zip(&rows.tokens)
            .zip(rows.vectors.chunks_exact(rows.numbers as usize))
        {
            visit(passage, tokens, vector)?;
        }
        Ok(())
    })
}

pub fn inspect_groups<L: Records>(
    ledger: &L,
    version: &Version,
    state: &State,
    visit: impl FnMut(usize, &Group, &[u8], &Vectors<'_>) -> Result<(), L::Error>,
) -> Result<(), Error<L::Error>> {
    inspect_groups_and_next(ledger, version, state, visit).map(|_| ())
}

/// Check a current state and return the first group it does not yet serve.
pub fn inspect_groups_and_next<L: Records>(
    ledger: &L,
    version: &Version,
    state: &State,
    mut visit: impl FnMut(usize, &Group, &[u8], &Vectors<'_>) -> Result<(), L::Error>,
) -> Result<Option<Hash>, Error<L::Error>> {
    state.check_counts()?;
    if !state.current() {
        return Err(damage("meaning state uses another maker or cut"));
    }
    let text = required(ledger, &version.record)?;
    let mut groups = groups(text_record(&text, version)?);
    let mut counts = (0, 0);
    for (i, &given) in state.groups.iter().enumerate() {
        let group = groups
            .next()
            .ok_or_else(|| damage("meaning state has too many groups"))?;
        if group.given != given && !plant("meaning-check-groups-unchecked") {
            return Err(damage("meaning state group disagrees with served text"));
        }
        let key = group_key(version.fingerprint, given).map_err(Error::Damage)?;
        let bytes = ledger.bytes(&key).map_err(Error::Ledger)?;
        let Some(bytes) = bytes else {
            if plant("meaning-check-missing-group-unchecked") {
                counts.0 += group.passages.len() as u64;
                continue;
            }
            return Err(damage("meaning record is missing"));
        };
        let rows = read_vectors(&bytes, &key).map_err(Error::Damage)?;
        if rows.sources.len() != group.passages.len()
            || (rows.sources != group.sources
                && !plant("meaning-check-groups-unchecked")
                && !plant("meaning-check-sources-unchecked"))
        {
            return Err(damage("meaning sources disagree with served text"));
        }
        counts.0 += rows.sources.len() as u64;
        counts.1 += rows
            .tokens
            .iter()
            .filter(|&&tokens| tokens > TOKEN_LIMIT)
            .count() as u64;
        visit(i, &group, &key, &rows).map_err(Error::Ledger)?;
    }
    let next = groups.next().map(|group| group.given);
    if next.is_some() != state.prefix() || counts != (state.passages, state.over_limit) {
        return Err(damage("meaning state counts disagree with its passages"));
    }
    Ok(next)
}
