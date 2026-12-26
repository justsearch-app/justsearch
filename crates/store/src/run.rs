//! One table file: blocks of ordered entries, then an index of the blocks with a saved filter.
use crate::{
    Error, Options, Plant, Result,
    codec::{self, Cursor},
    disk::Disk,
};
use std::{collections::BTreeMap, sync::Arc};
const MAGIC: &[u8] = b"JSRUN001";
pub const FORM: u32 = 2;
const HEADER: usize = 60;
const PROBES: u64 = 11;
const BITS_PER_ITEM: u64 = 16;
pub(crate) type Row = (Vec<u8>, Option<Vec<u8>>);
pub(crate) type Rows = BTreeMap<Vec<u8>, Option<Vec<u8>>>;
#[derive(Clone, Debug)]
pub(crate) struct Block {
    first: Vec<u8>,
    last: Vec<u8>,
    offset: u64,
    length: usize,
    record_kinds: std::sync::OnceLock<u64>,
}
#[derive(Clone, Debug)]
pub(crate) struct Index {
    pub blocks: Vec<Block>,
    filter: Vec<u8>,
    bits: u64,
    /// Length of the index section in its file, checksum included.
    section: u64,
}
/// The hash of the saved filter. Fixed by the README: a file written by one build is read by
/// another, so it cannot be the standard library's own hash.
fn hash(item: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in item {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}
fn probes(h: u64, bits: u64) -> impl Iterator<Item = u64> {
    let step = h.rotate_left(32) | 1;
    (0..PROBES).map(move |i| h.wrapping_add(step.wrapping_mul(i)) % bits)
}
/// What is hashed for a key: the key, and for a record key also its namespace and fingerprint.
fn items(key: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::once(key).chain((key.first() == Some(&1) && key.len() >= 33).then(|| &key[..33]))
}
fn filter(hashes: &[u64], plant: &Plant) -> (Vec<u8>, u64) {
    let bits = (hashes.len() as u64).saturating_mul(BITS_PER_ITEM).max(1);
    let mut bytes = vec![0u8; bits.div_ceil(8) as usize];
    if plant.is("filter-not-saved") {
        bytes.fill(0xff);
        let spare = (bytes.len() as u64 * 8 - bits) as u32;
        if let Some(last) = bytes.last_mut() {
            *last = 0xff >> spare;
        }
        return (bytes, bits);
    }
    for (i, h) in hashes.iter().enumerate() {
        if plant.is("filter-forgets-keys") && i % 2 == 1 {
            continue;
        }
        for bit in probes(*h, bits) {
            bytes[(bit / 8) as usize] |= 1 << (bit % 8);
        }
    }
    (bytes, bits)
}
impl Index {
    pub(crate) fn may_contain(&self, key: &[u8]) -> bool {
        #[cfg(feature = "planted")]
        if Plant::open().is("filter-not-asked") {
            return true;
        }
        probes(hash(key), self.bits)
            .all(|bit| self.filter[(bit / 8) as usize] & (1 << (bit % 8)) != 0)
    }
    /// What this index counts for in the reader's cache: the length of its section in the file.
    pub(crate) fn weight(&self) -> u64 {
        self.section
    }
}
/// A table file ready to be written, with what its commit will say about it.
pub(crate) struct Written {
    pub bytes: Vec<u8>,
    pub index: Index,
    pub entries: u64,
    pub deletions: u64,
    pub first: Vec<u8>,
    pub last: Vec<u8>,
}
/// Builds one table file from entries given in rising key order.
pub(crate) struct Builder {
    out: Vec<u8>,
    blocks: Vec<Block>,
    block: Vec<u8>,
    block_first: Vec<u8>,
    first: Vec<u8>,
    last: Vec<u8>,
    hashes: Vec<u64>,
    entries: u64,
    deletions: u64,
    /// Bytes the sealed blocks take in the index section.
    listed: u64,
}
/// Bytes of an index section: the count, the blocks' lines, the filter of so many hashed
/// items with its length, and the checksum.
fn section_bytes(listed: u64, hashed: u64) -> u64 {
    4 + listed + 8 + hashed.saturating_mul(BITS_PER_ITEM).max(1).div_ceil(8) + 32
}
/// Bytes of one block's line in the index section.
fn line_bytes(first: usize, last: usize) -> u64 {
    (4 + first + 4 + last + 16) as u64
}
fn changed_prefix(first: &[u8], key: &[u8]) -> bool {
    first.first() != key.first() || (key.first() == Some(&0) && first.get(1) != key.get(1))
}
/// Whether a row can stand in a table file by itself within the bounds of an index section
/// and of a file. What cannot is refused when it is staged, so that no step meets it later.
pub(crate) fn stands_alone(key: &[u8], value: usize, o: &Options) -> Result<()> {
    if o.plant_index_unbounded() {
        return Ok(());
    }
    let section = section_bytes(line_bytes(key.len(), key.len()), items(key).count() as u64);
    let file = (HEADER + 8 + key.len() + value + 32) as u64 + section;
    if section > o.max_index_bytes as u64 || file > o.max_file_bytes {
        return Err(Error::usage("row exceeds the index or file bound"));
    }
    Ok(())
}
impl Builder {
    pub fn new() -> Self {
        Self {
            out: vec![0; HEADER],
            blocks: Vec::new(),
            block: Vec::new(),
            block_first: Vec::new(),
            first: Vec::new(),
            last: Vec::new(),
            hashes: Vec::new(),
            entries: 0,
            deletions: 0,
            listed: 0,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }
    /// Bytes of the blocks so far, the one being filled included with the 32 bytes that will
    /// seal it: a file ended now would hold exactly this much in blocks.
    pub fn block_bytes(&self) -> u64 {
        let pending = match self.block.len() {
            0 => 0,
            n => n + 32,
        };
        (self.out.len() - HEADER + pending) as u64
    }
    /// Whether the file ends before this entry: its blocks have reached the target, or the
    /// entry would open a block whose checksum takes them past the target plus the entry, or
    /// with the entry a bound of the form would be passed.
    pub fn ends_before(&self, key: &[u8], value: Option<&[u8]>, o: &Options) -> bool {
        let bytes = self.block_bytes();
        !self.is_empty()
            && (bytes >= o.table_file_bytes
                || (self.opens_block(key, value, o) && bytes + 32 > o.table_file_bytes)
                || self.bound_before(key, value, o)
                || o.separate_key_prefixes && changed_prefix(&self.first, key))
    }
    /// Whether, with this entry, the file's index section would pass `max_index_bytes` or the
    /// file `max_file_bytes`: then the file ends before it, whatever its target, so that no
    /// step fails on a bound where smaller files do.
    pub fn bound_before(&self, key: &[u8], value: Option<&[u8]>, o: &Options) -> bool {
        if self.is_empty() || o.plant_index_unbounded() {
            return false;
        }
        let entry = (8 + key.len() + value.map_or(0, <[u8]>::len)) as u64;
        let (lines, blocks) = if self.block.is_empty() {
            (line_bytes(key.len(), key.len()), entry + 32)
        } else if self.opens_block(key, value, o) {
            (
                line_bytes(self.block_first.len(), self.last.len())
                    + line_bytes(key.len(), key.len()),
                self.block.len() as u64 + 32 + entry + 32,
            )
        } else {
            (
                line_bytes(self.block_first.len(), key.len()),
                self.block.len() as u64 + entry + 32,
            )
        };
        let hashed = (self.hashes.len() + items(key).count()) as u64;
        let section = section_bytes(self.listed + lines, hashed);
        section > o.max_index_bytes as u64
            || self.out.len() as u64 + blocks + section > o.max_file_bytes
    }
    fn opens_block(&self, key: &[u8], value: Option<&[u8]>, o: &Options) -> bool {
        !self.block.is_empty()
            && (self.block.len() + key.len() + value.map_or(0, <[u8]>::len) + 8 > o.block_bytes
                || o.separate_key_prefixes && changed_prefix(&self.block_first, key))
    }
    fn seal_block(&mut self) {
        if self.block.is_empty() {
            return;
        }
        let bytes = codec::seal(std::mem::take(&mut self.block));
        self.listed += line_bytes(self.block_first.len(), self.last.len());
        self.blocks.push(Block {
            first: std::mem::take(&mut self.block_first),
            last: self.last.clone(),
            offset: self.out.len() as u64,
            length: bytes.len(),
            record_kinds: Default::default(),
        });
        self.out.extend_from_slice(&bytes);
    }
    pub fn push(&mut self, key: &[u8], value: Option<&[u8]>, o: &Options) -> Result<()> {
        if self.entries > 0 && self.last.as_slice() >= key {
            return Err(Error::damage("table entries out of order"));
        }
        if self.opens_block(key, value, o) {
            self.seal_block();
        }
        if self.block.is_empty() {
            self.block_first = key.to_vec();
        }
        if self.entries == 0 {
            self.first = key.to_vec();
        }
        self.last = key.to_vec();
        codec::sized(&mut self.block, key)?;
        if let Some(v) = value {
            codec::sized(&mut self.block, v)?;
        } else {
            self.block.extend_from_slice(&u32::MAX.to_le_bytes());
            self.deletions += 1;
        }
        self.entries += 1;
        self.hashes.extend(items(key).map(hash));
        Ok(())
    }
    pub fn finish(mut self, o: &Options, plant: &Plant) -> Result<Written> {
        self.seal_block();
        let at = self.out.len() as u64;
        let mut idx = Vec::new();
        idx.extend_from_slice(&(self.blocks.len() as u32).to_le_bytes());
        for b in &self.blocks {
            codec::sized(&mut idx, &b.first)?;
            codec::sized(&mut idx, &b.last)?;
            idx.extend_from_slice(&b.offset.to_le_bytes());
            idx.extend_from_slice(&(b.length as u64).to_le_bytes());
        }
        let (filter, bits) = filter(&self.hashes, plant);
        idx.extend_from_slice(&bits.to_le_bytes());
        idx.extend_from_slice(&filter);
        let idx = codec::seal(idx);
        if idx.len() > o.max_index_bytes {
            return Err(Error::usage("run index exceeds bound"));
        }
        let mut h = codec::header(MAGIC, FORM);
        h.extend_from_slice(&at.to_le_bytes());
        h.extend_from_slice(&(idx.len() as u64).to_le_bytes());
        self.out[..HEADER].copy_from_slice(&codec::seal(h));
        self.out.extend_from_slice(&idx);
        Ok(Written {
            bytes: self.out,
            index: Index {
                blocks: self.blocks,
                filter,
                bits,
                section: idx.len() as u64,
            },
            entries: self.entries,
            deletions: self.deletions,
            first: self.first,
            last: self.last,
        })
    }
}
/// Where the index section is; reads the 60-byte header and nothing else.
fn header(
    disk: &dyn Disk,
    name: &str,
    length: u64,
    options: &Options,
    verify: bool,
) -> Result<(u64, u64)> {
    if length < HEADER as u64 + 36 || length > options.max_file_bytes {
        return Err(Error::damage("run length"));
    }
    if disk.length(name)? != length {
        return Err(Error::damage("run file length"));
    }
    let h = disk.read(name, 0, HEADER)?;
    let mut c = Cursor::new(codec::checked(&h, verify)?, options.max_item_bytes);
    c.form(MAGIC, FORM)?;
    let at = c.u64()?;
    let len = c.u64()?;
    c.done()?;
    let index_bound = options.max_index_bytes as u64;
    #[cfg(feature = "planted")]
    let index_bound = if Plant::open().is("length-unbounded") {
        u64::MAX
    } else {
        index_bound
    };
    if at < HEADER as u64 || at > length || len != length - at || len > index_bound {
        return Err(Error::damage("run index length"));
    }
    Ok((at, len))
}
/// Tells another form apart from damage without reading the index.
pub(crate) fn form(
    disk: &dyn Disk,
    name: &str,
    length: u64,
    options: &Options,
    verify: bool,
) -> Result<()> {
    header(disk, name, length, options, verify).map(|_| ())
}
pub(crate) fn index(
    disk: &dyn Disk,
    name: &str,
    length: u64,
    options: &Options,
    verify: bool,
) -> Result<Index> {
    let (at, len) = header(disk, name, length, options, verify)?;
    let bytes = disk.read(name, at, len as usize)?;
    let mut c = Cursor::new(codec::checked(&bytes, verify)?, options.max_item_bytes);
    let count = c.u32()? as usize;
    if count > c.bytes.len() / 24 {
        return Err(Error::damage("run index count"));
    }
    let mut blocks: Vec<Block> = Vec::new();
    let mut end = HEADER as u64;
    for _ in 0..count {
        let first = c.sized()?.to_vec();
        let last = c.sized()?.to_vec();
        let offset = c.u64()?;
        let length = c.u64()?;
        if first > last
            || blocks.last().is_some_and(|b| b.last >= first)
            || offset != end
            || offset > at
            || length > at - offset
            || length < 32
            || length > options.max_block_bytes() as u64
        {
            return Err(Error::damage("run block index"));
        }
        end = offset + length;
        blocks.push(Block {
            first,
            last,
            offset,
            length: length as usize,
            record_kinds: Default::default(),
        });
    }
    if end != at {
        return Err(Error::damage("unindexed run bytes"));
    }
    let bits = c.u64()?;
    let left = (c.bytes.len() - c.pos) as u64;
    // Compared as a count of bits, so no length is formed before it is known to fit.
    if bits == 0 || bits > left.saturating_mul(8) || bits.div_ceil(8) != left {
        return Err(Error::damage("run filter length"));
    }
    let filter = c.take(left as usize)?.to_vec();
    c.done()?;
    let spare = (left * 8 - bits) as u32;
    if spare > 0 && filter.last().is_some_and(|last| last >> (8 - spare) != 0) {
        return Err(Error::damage("run filter padding"));
    }
    Ok(Index {
        blocks,
        filter,
        bits,
        section: len,
    })
}
/// Validate the whole block, including rows after a matching point. Only the
/// caller decides which of those rows need to outlive the read buffer.
fn block<const PAGE: bool>(
    disk: &dyn Disk,
    name: &str,
    b: &Block,
    options: &Options,
    verify: bool,
    mut visit: impl FnMut(&[u8], Option<&[u8]>),
) -> Result<()> {
    let bytes = if PAGE {
        disk.read_page(name, b.offset, b.length)?
    } else {
        disk.read(name, b.offset, b.length)?
    };
    let mut c = Cursor::new(codec::checked(&bytes, verify)?, options.max_item_bytes);
    let (mut first, mut prior) = (None, None);
    while c.pos < c.bytes.len() {
        let key = c.sized()?;
        let n = c.u32()?;
        let value = if n == u32::MAX {
            None
        } else {
            if n as usize > options.max_item_bytes {
                return Err(Error::damage("value exceeds bound"));
            }
            Some(c.take(n as usize)?)
        };
        if prior.is_some_and(|k| k >= key) {
            return Err(Error::damage("run keys out of order"));
        }
        first.get_or_insert(key);
        prior = Some(key);
        visit(key, value);
    }
    if first != Some(b.first.as_slice()) || prior != Some(b.last.as_slice()) {
        return Err(Error::damage("block differs from index"));
    }
    Ok(())
}
pub(crate) fn get(
    disk: &dyn Disk,
    name: &str,
    index: &Index,
    key: &[u8],
    o: &Options,
    verify: bool,
) -> Result<Option<Option<Vec<u8>>>> {
    if !index.may_contain(key) {
        return Ok(None);
    }
    let i = index.blocks.partition_point(|b| b.last.as_slice() < key);
    let Some(b) = index.blocks.get(i).filter(|b| b.first.as_slice() <= key) else {
        return Ok(None);
    };
    let mut found = None;
    block::<false>(disk, name, b, o, verify, |k, v| {
        if found.is_none() && k == key {
            found = Some(v.map(<[u8]>::to_vec));
        }
    })?;
    Ok(found)
}
// A record pointer starts with namespace and fingerprint. Hash the next
// eight bytes, including the length and start of the kind, into a small
// conservative mask. Collisions cost a read; they can never hide a key.
fn record_bit(key: &[u8]) -> Option<u64> {
    #[cfg(feature = "planted")]
    if Plant::open().is("record-kind-mask-disabled") {
        return None;
    }
    if key.first() != Some(&1) {
        return None;
    }
    Some(1 << (hash(key.get(33..41)?) % 64))
}
/// The entries of one file from `start` up to `end`, one block in memory at a time.
pub(crate) struct Walk {
    index: Arc<Index>,
    next: usize,
    rows: std::vec::IntoIter<Row>,
    pub head: Option<Row>,
    start: Vec<u8>,
    end: Option<Vec<u8>>,
    record_bit: Option<u64>,
}
impl Walk {
    pub fn new(index: Arc<Index>, start: &[u8], end: Option<&[u8]>) -> Self {
        let next = index.blocks.partition_point(|b| b.last.as_slice() < start);
        Self {
            index,
            next,
            rows: Vec::new().into_iter(),
            head: None,
            start: start.to_vec(),
            end: end.map(<[u8]>::to_vec),
            record_bit: record_bit(start)
                .filter(|_| crate::reader::prefix_end(start).as_deref() == end),
        }
    }
    pub fn advance(
        &mut self,
        disk: &dyn Disk,
        name: &str,
        o: &Options,
        verify: bool,
    ) -> Result<()> {
        loop {
            if let Some(row) = self.rows.next() {
                if row.0 < self.start {
                    continue;
                }
                if self.end.as_ref().is_some_and(|e| &row.0 >= e) {
                    self.head = None;
                    return Ok(());
                }
                self.head = Some(row);
                return Ok(());
            }
            let Some(b) = self.index.blocks.get(self.next) else {
                self.head = None;
                return Ok(());
            };
            if self.end.as_ref().is_some_and(|e| &b.first >= e) {
                self.head = None;
                return Ok(());
            }
            self.next += 1;
            if let Some(bit) = self.record_bit
                && b.record_kinds.get().is_some_and(|kinds| kinds & bit == 0)
            {
                continue;
            }
            let mut rows = Vec::new();
            block::<true>(disk, name, b, o, verify, |k, v| {
                rows.push((k.to_vec(), v.map(<[u8]>::to_vec)));
            })?;
            if self.record_bit.is_some() {
                b.record_kinds.get_or_init(|| {
                    rows.iter()
                        .filter_map(|(k, _)| record_bit(k))
                        .fold(0, |mask, bit| mask | bit)
                });
            }
            self.rows = rows.into_iter();
        }
    }
}
/// What a full check compares a file with: its commit's words about it and its own filter.
pub(crate) struct Audit {
    hashes: Vec<u64>,
    pub entries: u64,
    pub deletions: u64,
    pub first: Option<Vec<u8>>,
    pub last: Vec<u8>,
}
impl Audit {
    pub fn new() -> Self {
        Self {
            hashes: Vec::new(),
            entries: 0,
            deletions: 0,
            first: None,
            last: Vec::new(),
        }
    }
    pub fn see(&mut self, row: &Row) {
        if self.first.is_none() {
            self.first = Some(row.0.clone());
        }
        self.last.clone_from(&row.0);
        self.entries += 1;
        self.deletions += u64::from(row.1.is_none());
        self.hashes.extend(items(&row.0).map(hash));
    }
    /// The filter the entries seen should have gives the one the file holds.
    pub fn filter_matches(&self, index: &Index) -> bool {
        let (bytes, bits) = filter(&self.hashes, &Plant::default());
        bits == index.bits && bytes == index.filter
    }
}
