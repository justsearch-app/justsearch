//! Word pieces in the store: reading them, the marks of their replaced documents, and merging.
use crate::{Result, damage, model::end, plant, word_error};
use jsr_store::{Reader, Writer};
use jsr_wordindex::{Limits, Marks, Piece, ReadAt, Sink, View};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{self, Read},
    rc::Rc,
    sync::mpsc,
    thread,
};

// Keep only short, verified ranges across typing requests. A dictionary
// lookup probes many distant pages to compare just a few bytes on each.
// A collision replaces an entry and never serves a different range.
const PROBE_BYTES: usize = 60; // through the pair of list descriptors
const PROBE_BITS: u32 = 14;

#[derive(Clone, Copy)]
struct Probe {
    at: u64,
    piece: u16,
    len: u8,
    data: [u8; PROBE_BYTES],
}

pub(crate) struct Probes {
    reader: jsr_store::ReaderId,
    slots: Vec<Cell<Probe>>,
}

impl Probes {
    pub fn new(reader: &Reader, documents: u64) -> Self {
        // Even a small vocabulary needs room for several binary searches.
        let count = documents.clamp(1024, 1 << PROBE_BITS).next_power_of_two();
        let empty = Probe {
            at: 0,
            piece: 0,
            len: 0,
            data: [0; PROBE_BYTES],
        };
        Self {
            reader: reader.id(),
            slots: vec![Cell::new(empty); count as usize],
        }
    }

    pub fn valid_for(&self, reader: &Reader) -> bool {
        reader.is_pinned_as(&self.reader)
    }
}

// 128 fixed pages hold document blocks, directories, lengths and selected identities.
// Each piece retains at most 2 MiB, whatever its size.
pub struct StoredPiece<'a> {
    pub reader: &'a Reader,
    pub name: String,
    pub length: u64,
    pub(crate) probes: Option<(&'a Probes, u16)>,
    cache: std::cell::RefCell<std::collections::VecDeque<(u64, Vec<u8>)>>,
}
impl<'a> StoredPiece<'a> {
    pub fn new(reader: &'a Reader, name: String, length: u64) -> Self {
        Self {
            reader,
            name,
            length,
            probes: None,
            cache: Default::default(),
        }
    }
}
impl ReadAt for StoredPiece<'_> {
    fn len(&self) -> u64 {
        self.length
    }
    fn read_at(&self, position: u64, bytes: &mut [u8]) -> io::Result<()> {
        if position > self.length || bytes.len() as u64 > self.length - position {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let Some((cache, piece)) = self.probes.filter(|_| bytes.len() <= PROBE_BYTES) else {
            return self.read_pages(position, bytes);
        };
        // Piece ordinals follow the pinned manifest's immutable name order.
        // Multiplicative hashing spreads nearby offsets over the power-of-two table.
        let hash = (position ^ (u64::from(piece) << 32)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let bits = cache.slots.len().ilog2();
        let slot = (hash >> (64 - bits)) as usize;
        // A pair avoids alternating misses when the same dictionary
        // offset and word repeatedly map to the same bucket.
        let first = &cache.slots[slot & !1];
        let second = &cache.slots[slot | 1];
        let matches = |p: Probe| p.at == position && p.piece == piece;
        let mut probe = first.get();
        let promote = !matches(probe);
        if promote {
            probe = second.get();
        }
        if matches(probe) && usize::from(probe.len) >= bytes.len() {
            bytes.copy_from_slice(&probe.data[..bytes.len()]);
        } else {
            // A word's length is read first. Grow that entry in place so
            // the four-byte prefix cannot evict the other word in the pair.
            self.read_pages(position, bytes)?;
            probe.at = position;
            probe.piece = piece;
            probe.len = bytes.len() as u8;
            probe.data[..bytes.len()].copy_from_slice(bytes);
        }
        if promote {
            second.set(first.replace(probe));
        } else {
            first.set(probe);
        }
        Ok(())
    }
}

impl StoredPiece<'_> {
    fn read_pages(&self, mut position: u64, mut bytes: &mut [u8]) -> io::Result<()> {
        let page_bytes = self.reader.max_item_bytes().min(16_384) as u64;
        while !bytes.is_empty() {
            let page = position / page_bytes * page_bytes;
            let mut cache = self.cache.borrow_mut();
            let index = cache.iter().position(|(p, _)| *p == page);
            let cached = if let Some(i) = index {
                cache
                    .remove(i)
                    .ok_or_else(|| io::Error::other("piece cache"))?
            } else {
                let n = (self.length - page).min(page_bytes) as usize;
                let data = self
                    .reader
                    .piece(&self.name, page, n)
                    .map_err(io::Error::other)?
                    .ok_or_else(|| io::Error::other("missing piece"))?;
                if data.len() != n {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                (page, data)
            };
            let offset = (position - page) as usize;
            let n = bytes.len().min(cached.1.len() - offset);
            bytes[..n].copy_from_slice(&cached.1[offset..offset + n]);
            cache.push_front(cached);
            cache.truncate(if plant("piece-cache-four-pages") {
                4
            } else {
                128
            });
            position += n as u64;
            bytes = &mut bytes[n..];
        }
        Ok(())
    }
}
/// Documents one row of marks covers, a bit each: 512 bytes.
pub const MARK_BLOCK: u32 = 4096;
const MARK_BYTES: usize = (MARK_BLOCK / 8) as usize;
fn mark_prefix(name: &str) -> Vec<u8> {
    let mut k = vec![b'd'];
    k.extend(name.as_bytes());
    k.push(0);
    k
}
/// The row of one block of a piece's documents: `d`, the piece's name, a zero byte and the
/// block's number, big-endian.
pub fn mark_key(name: &str, block: u32) -> Vec<u8> {
    let mut k = mark_prefix(name);
    k.extend(block.to_be_bytes());
    k
}
/// The row that counts a piece's marked documents: `n` and the piece's name.
pub fn count_key(name: &str) -> Vec<u8> {
    let mut k = vec![b'n'];
    k.extend(name.as_bytes());
    k
}
fn bit(row: &[u8], document: u32) -> bool {
    let i = (document % MARK_BLOCK) as usize;
    row.get(i / 8)
        .is_some_and(|byte| byte & (1 << (i % 8)) != 0)
}
pub fn marked(reader: &Reader, name: &str) -> Result<u64> {
    match reader.get(&count_key(name))? {
        Some(b) => Ok(u64::from_le_bytes(
            b.as_slice()
                .try_into()
                .map_err(|_| damage("mark count row"))?,
        )),
        None => Ok(0),
    }
}
/// Whether a piece still holds words of a document that was replaced or removed.
pub fn any_marked(reader: &Reader) -> Result<bool> {
    for (name, _) in reader.pieces()? {
        if marked(reader, &name)? > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}
/// All marks of one piece, as its rows hold them.
#[derive(Default)]
pub struct PieceMarks {
    pub rows: BTreeMap<u32, Vec<u8>>,
    pub count: u64,
}
impl PieceMarks {
    /// One pass over the piece's rows.
    pub fn load(reader: &Reader, name: &str) -> Result<Self> {
        let prefix = mark_prefix(name);
        let mut page = crate::run::Page::new(prefix.clone(), end(&prefix));
        let mut marks = Self::default();
        while let Some((k, row)) = page.next(reader)? {
            let block = k
                .get(prefix.len()..)
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .ok_or_else(|| damage("mark row key"))?;
            if row.len() != MARK_BYTES {
                return Err(damage("mark row length"));
            }
            marks.count += row.iter().map(|b| u64::from(b.count_ones())).sum::<u64>();
            marks.rows.insert(u32::from_be_bytes(block), row);
        }
        Ok(marks)
    }
    pub fn has(&self, document: u32) -> bool {
        self.rows
            .get(&(document / MARK_BLOCK))
            .is_some_and(|row| bit(row, document))
    }
    fn beyond(&self, documents: u32) -> bool {
        self.rows.iter().any(|(block, row)| {
            (0..MARK_BLOCK).any(|i| {
                bit(row, i)
                    && u64::from(*block) * u64::from(MARK_BLOCK) + u64::from(i)
                        >= u64::from(documents)
            })
        })
    }
}
impl Marks for PieceMarks {
    fn contains(&self, document: u32) -> jsr_wordindex::Result<bool> {
        Ok(self.has(document))
    }
    fn count(&self) -> u64 {
        self.count
    }
    fn outside(&self, documents: u32) -> jsr_wordindex::Result<bool> {
        Ok(self.beyond(documents))
    }
}
/// The marks of the pieces read last: a search or a listing goes through the pieces one after
/// another and holds the marks of these few, whatever the number of pieces.
pub struct MarksCache {
    held: RefCell<VecDeque<(String, Rc<PieceMarks>)>>,
}
impl MarksCache {
    pub const PIECES: usize = 4;
    pub fn new() -> Self {
        Self {
            held: RefCell::new(VecDeque::new()),
        }
    }
    fn get(&self, reader: &Reader, name: &str) -> Result<Rc<PieceMarks>> {
        let mut held = self.held.borrow_mut();
        // Consecutive postings usually ask about the piece already in front.
        if let Some((n, marks)) = held.front()
            && n == name
        {
            return Ok(marks.clone());
        }
        if let Some(i) = held.iter().position(|(n, _)| n == name)
            && let Some(found) = held.remove(i)
        {
            held.push_front(found);
        } else {
            held.push_front((name.to_owned(), Rc::new(PieceMarks::load(reader, name)?)));
            held.truncate(Self::PIECES);
        }
        held.front()
            .map(|(_, marks)| marks.clone())
            .ok_or_else(|| damage("marks cache"))
    }
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        self.held.borrow().len()
    }
}
/// One piece's marks for a search: the count from its row, the bits loaded when first asked.
pub struct Marked<'a> {
    reader: &'a Reader,
    name: &'a str,
    count: u64,
    cache: &'a MarksCache,
}
impl<'a> Marked<'a> {
    pub fn new(reader: &'a Reader, name: &'a str, cache: &'a MarksCache) -> Result<Self> {
        Ok(Self {
            reader,
            name,
            count: marked(reader, name)?,
            cache,
        })
    }
    fn loaded(&self) -> jsr_wordindex::Result<Rc<PieceMarks>> {
        self.cache
            .get(self.reader, self.name)
            .map_err(|e| jsr_wordindex::Error::Io(io::Error::other(e)))
    }
}
impl Marks for Marked<'_> {
    fn contains(&self, document: u32) -> jsr_wordindex::Result<bool> {
        Ok(self.count != 0 && self.loaded()?.has(document))
    }
    fn count(&self) -> u64 {
        self.count
    }
    fn outside(&self, documents: u32) -> jsr_wordindex::Result<bool> {
        Ok(self.count != 0 && self.loaded()?.beyond(documents))
    }
}
/// Marks set since the last commit: rows are read once, changed here and written at the commit.
#[derive(Default)]
pub struct StagedMarks {
    /// Whose documents are to be marked. They are looked for together at the commit: looking for
    /// each when it goes opened every piece again for every file, and a large folder taken out
    /// kept a slow computer busy for many minutes. Bounded as the rows of a commit are.
    retired: BTreeSet<Vec<u8>>,
    rows: BTreeMap<(String, u32), Vec<u8>>,
    counts: BTreeMap<String, u64>,
}
impl StagedMarks {
    fn mark(&mut self, reader: &Reader, name: &str, document: u32) -> Result<()> {
        let block = document / MARK_BLOCK;
        let slot = (name.to_owned(), block);
        if !self.rows.contains_key(&slot) {
            let row = reader
                .get(&mark_key(name, block))?
                .unwrap_or_else(|| vec![0; MARK_BYTES]);
            if row.len() != MARK_BYTES {
                return Err(damage("mark row length"));
            }
            self.rows.insert(slot.clone(), row);
        }
        if !self.counts.contains_key(name) {
            self.counts.insert(name.to_owned(), marked(reader, name)?);
        }
        let row = self.rows.get_mut(&slot).ok_or_else(|| damage("mark row"))?;
        if !bit(row, document) {
            let i = (document % MARK_BLOCK) as usize;
            row[i / 8] |= 1 << (i % 8);
            *self.counts.entry(name.to_owned()).or_default() += 1;
        }
        Ok(())
    }
    /// The document of this identity is marked at the commit, in every piece that holds it.
    pub fn retire(&mut self, identity: &[u8]) {
        self.retired.insert(identity.to_vec());
    }
    /// Each piece is opened once and asked in the order of its own documents.
    fn find(&mut self, reader: &Reader) -> Result<()> {
        let retired = std::mem::take(&mut self.retired);
        if retired.is_empty() {
            return Ok(());
        }
        for (name, length) in reader.pieces()? {
            let source = StoredPiece::new(reader, name.clone(), length);
            let piece = Piece::open(&source, Limits::default()).map_err(word_error)?;
            for identity in &retired {
                let found = if plant("removed-files-open-every-piece") {
                    let source = StoredPiece::new(reader, name.clone(), length);
                    let piece = Piece::open(&source, Limits::default()).map_err(word_error)?;
                    piece.find_document(identity)
                } else {
                    piece.find_document(identity)
                };
                if let Some(id) = found.map_err(word_error)? {
                    self.mark(reader, &name, id)?;
                }
            }
        }
        Ok(())
    }
    pub fn write(&mut self, writer: &mut Writer) -> Result<()> {
        self.find(writer.reader())?;
        for ((name, block), row) in std::mem::take(&mut self.rows) {
            writer.put(&mark_key(&name, block), &row)?;
        }
        for (name, count) in std::mem::take(&mut self.counts) {
            if count > 0 {
                writer.put(&count_key(&name), &count.to_le_bytes())?;
            }
        }
        Ok(())
    }
}
/// What the planner knows of a piece.
#[derive(Clone, Debug)]
pub struct Held {
    pub name: String,
    pub length: u64,
    pub documents: u64,
    pub terms: u64,
    pub marked: u64,
}
pub fn held(reader: &Reader) -> Result<Vec<Held>> {
    reader
        .pieces()?
        .into_iter()
        .map(|(name, length)| {
            let source = StoredPiece::new(reader, name.clone(), length);
            let piece = Piece::open(&source, Limits::default()).map_err(word_error)?;
            Ok(Held {
                documents: u64::from(piece.document_count()),
                terms: u64::from(piece.term_count()),
                marked: marked(reader, &name)?,
                name,
                length,
            })
        })
        .collect()
}
/// Which pieces a merge may choose from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// Eight pieces of one tier of size.
    Tiers,
    /// Up to eight pieces whatever their sizes: the small driver ends a run with few pieces.
    Any,
    /// Two pieces whatever their sizes: upkeep on request.
    Pair,
}
// Tiers are derived from immutable piece lengths, with no table mutation per merge.
fn tier(length: u64) -> u64 {
    let mut size = length / 16_384;
    let mut tier = 0;
    while size >= 8 {
        size /= 8;
        tier += 1;
    }
    tier
}
/// The pieces the next merge takes, by their places in `held`; none when no merge is due.
/// A piece whose documents are marked by half or more is written again alone, whatever its
/// size. Otherwise pieces are taken in order of name, each one that still fits: the lengths
/// sum to at most `bound`, and documents, words and bytes stay within what one piece may hold,
/// so a merge is never started that would fail on a ceiling. The taking starts at the first
/// piece from which two or more fit, so a piece near the bound does not keep the ones after
/// it from being merged.
pub fn plan(held: &[Held], mode: Mode, bound: u64, limits: &Limits) -> Vec<usize> {
    if let Some(i) = held
        .iter()
        .position(|h| h.marked > 0 && h.marked * 2 >= h.documents)
    {
        return vec![i];
    }
    let unbounded = plant("merge-unbounded");
    let most = if mode == Mode::Pair { 2 } else { 8 };
    let fit = |group: &mut dyn Iterator<Item = usize>| {
        let group: Vec<usize> = group.collect();
        let starts = if plant("merge-starts-at-first") {
            group.len().min(1)
        } else {
            group.len()
        };
        for start in 0..starts {
            let (mut chosen, mut bytes, mut documents, mut terms) = (Vec::new(), 0u64, 0u64, 0u64);
            for &i in &group[start..] {
                let h = &held[i];
                let fits = bytes + h.length <= bound.min(limits.piece_bytes)
                    && documents + h.documents <= u64::from(limits.documents)
                    && terms + h.terms <= u64::from(limits.terms);
                if (fits || unbounded) && chosen.len() < most {
                    chosen.push(i);
                    bytes += h.length;
                    documents += h.documents;
                    terms += h.terms;
                }
            }
            if chosen.len() >= 2 {
                return chosen;
            }
        }
        Vec::new()
    };
    if mode != Mode::Tiers {
        return fit(&mut (0..held.len()));
    }
    let mut tiers: Vec<u64> = held.iter().map(|h| tier(h.length)).collect();
    tiers.sort_unstable();
    tiers.dedup();
    for t in tiers {
        let same = || (0..held.len()).filter(move |i| tier(held[*i].length) == t);
        if same().count() >= 8 {
            let chosen = fit(&mut same());
            if chosen.len() >= 2 {
                return chosen;
            }
        }
    }
    Vec::new()
}
struct Count(u64);
impl Sink for Count {
    fn write(&mut self, b: &[u8]) -> io::Result<()> {
        self.0 = self
            .0
            .checked_add(b.len() as u64)
            .ok_or_else(|| io::Error::other("piece length"))?;
        Ok(())
    }
}
struct ChannelSink<'a> {
    tx: mpsc::SyncSender<Vec<u8>>,
    buffer: Vec<u8>,
    /// Set when the consumer stopped taking bytes: its own error is the cause, this one a
    /// consequence.
    gone: &'a std::sync::atomic::AtomicBool,
}
impl<'a> ChannelSink<'a> {
    fn new(tx: mpsc::SyncSender<Vec<u8>>, gone: &'a std::sync::atomic::AtomicBool) -> Self {
        Self {
            tx,
            buffer: Vec::with_capacity(65_536),
            gone,
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            let bytes = std::mem::replace(&mut self.buffer, Vec::with_capacity(65_536));
            self.tx.send(bytes).map_err(|_| {
                self.gone.store(true, std::sync::atomic::Ordering::Relaxed);
                io::Error::other("piece consumer ended")
            })?;
        }
        Ok(())
    }
}
impl Sink for ChannelSink<'_> {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let n = bytes.len().min(65_536 - self.buffer.len());
            self.buffer.extend_from_slice(&bytes[..n]);
            bytes = &bytes[n..];
            if self.buffer.len() == 65_536 {
                self.flush()?;
            }
        }
        Ok(())
    }
}
struct ChannelReader {
    rx: mpsc::Receiver<Vec<u8>>,
    buffer: std::io::Cursor<Vec<u8>>,
}
impl Read for ChannelReader {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        loop {
            let n = self.buffer.read(b)?;
            if n > 0 {
                return Ok(n);
            }
            match self.rx.recv() {
                Ok(v) => self.buffer = std::io::Cursor::new(v),
                Err(_) => return Ok(0),
            }
        }
    }
}
/// One merge, if one is due, and how long its inputs were together: counted first, then streamed through a bounded channel to the
/// store's forward-only piece writer. Neither pass holds a piece; the producer's error aborts
/// publication. The inputs and the rows of their marks leave in the same commit.
pub fn merge_one(
    writer: &mut Writer,
    disk: std::sync::Arc<dyn jsr_store::disk::Disk>,
    options: jsr_store::Options,
    mode: Mode,
    bound: u64,
    limits: Limits,
) -> Result<Option<u64>> {
    let held = held(writer.reader())?;
    let chosen: Vec<&Held> = plan(&held, mode, bound, &limits)
        .into_iter()
        .map(|i| &held[i])
        .collect();
    if chosen.is_empty() {
        return Ok(None);
    }
    merge(writer, disk, options, &chosen, limits)?;
    Ok(Some(chosen.iter().map(|h| h.length).sum()))
}
/// Writes the first piece that has marks again without its marked documents: what a replaced
/// or forgotten file said is then in no piece.
pub fn rewrite_marked(
    writer: &mut Writer,
    disk: std::sync::Arc<dyn jsr_store::disk::Disk>,
    options: jsr_store::Options,
    limits: Limits,
) -> Result<bool> {
    let held = held(writer.reader())?;
    let Some(piece) = held.iter().find(|h| h.marked > 0) else {
        return Ok(false);
    };
    merge(writer, disk, options, &[piece], limits)?;
    Ok(true)
}
fn merge(
    writer: &mut Writer,
    disk: std::sync::Arc<dyn jsr_store::disk::Disk>,
    options: jsr_store::Options,
    chosen: &[&Held],
    limits: Limits,
) -> Result<()> {
    // The marks of the inputs are held for the merge; of nothing else.
    let deaths: Vec<PieceMarks> = chosen
        .iter()
        .map(|h| PieceMarks::load(writer.reader(), &h.name))
        .collect::<Result<_>>()?;
    let live: u64 = chosen
        .iter()
        .zip(&deaths)
        .map(|(h, d)| h.documents.saturating_sub(d.count))
        .sum();
    if live > 0 {
        // This separate reader pins the inputs while the writer streams the output.
        // The source is the writer's last commit and add_piece does not replace it.
        let name = format!("words-{:020}", writer.commit_number() + 1);
        let length = {
            let sources: Vec<_> = chosen
                .iter()
                .map(|h| StoredPiece::new(writer.reader(), h.name.clone(), h.length))
                .collect();
            let pieces: Vec<_> = sources
                .iter()
                .map(|s| Piece::open(s, Limits::default()).map_err(word_error))
                .collect::<Result<_>>()?;
            let views: Vec<_> = pieces
                .iter()
                .zip(&deaths)
                .map(|(piece, dead)| View { piece, dead })
                .collect();
            let mut count = Count(0);
            jsr_wordindex::merge(&views, &mut count, limits).map_err(word_error)?;
            count.0
        };
        let snapshot = jsr_store::Reader::open(disk, options)?;
        let (tx, rx) = mpsc::sync_channel(2);
        let deaths = &deaths;
        let gone = std::sync::atomic::AtomicBool::new(false);
        let gone = &gone;
        thread::scope(|scope| -> Result<()> {
            let producer = scope.spawn(|| -> Result<()> {
                let sources: Vec<_> = chosen
                    .iter()
                    .map(|h| StoredPiece::new(&snapshot, h.name.clone(), h.length))
                    .collect();
                let pieces: Vec<_> = sources
                    .iter()
                    .map(|s| Piece::open(s, Limits::default()).map_err(word_error))
                    .collect::<Result<_>>()?;
                let views: Vec<_> = pieces
                    .iter()
                    .zip(deaths)
                    .map(|(piece, dead)| View { piece, dead })
                    .collect();
                let mut sink = ChannelSink::new(tx, gone);
                jsr_wordindex::merge(&views, &mut sink, limits).map_err(word_error)?;
                sink.flush()?;
                Ok(())
            });
            let mut source = ChannelReader {
                rx,
                buffer: std::io::Cursor::new(Vec::new()),
            };
            let result = writer.add_piece_from_reader(&name, length, &mut source);
            drop(source);
            let generated = producer
                .join()
                .map_err(|_| damage("piece producer ended"))?;
            // A full disk stops the store's writer first; the merge then only finds its bytes
            // unread. Say what stopped the writer, not that the merge could not go on.
            if result.is_err()
                && gone.load(std::sync::atomic::Ordering::Relaxed)
                && !plant("merge-hides-writer-error")
            {
                return result;
            }
            generated?;
            result
        })?;
    }
    for (h, marks) in chosen.iter().zip(&deaths) {
        writer.drop_piece(&h.name)?;
        if plant("marks-kept") {
            continue;
        }
        for block in marks.rows.keys() {
            writer.delete(&mark_key(&h.name, *block))?;
        }
        if h.marked > 0 {
            writer.delete(&count_key(&h.name))?;
        }
    }
    writer.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, GeneratedSource, Index, Options};
    use jsr_store::memory::MemoryDisk;
    use std::{path::PathBuf, sync::Arc};

    fn piece(length: u64, documents: u64, terms: u64, marked: u64) -> Held {
        Held {
            name: String::new(),
            length,
            documents,
            terms,
            marked,
        }
    }
    fn sum(held: &[Held], chosen: &[usize]) -> u64 {
        chosen.iter().map(|i| held[*i].length).sum()
    }
    #[test]
    fn a_merge_is_planned_within_the_bound_and_the_ceilings() -> Result<()> {
        let limits = Limits {
            documents: 100,
            terms: 1_000,
            ..Limits::default()
        };
        // Ten pieces of one tier, 20,000 bytes each: with a bound of 70,000 three fit.
        let ten: Vec<_> = (0..10).map(|_| piece(20_000, 5, 50, 0)).collect();
        for mode in [Mode::Tiers, Mode::Any] {
            assert_eq!(plan(&ten, mode, 70_000, &limits), [0, 1, 2], "{mode:?}");
            assert_eq!(plan(&ten, mode, u64::MAX, &limits).len(), 8, "{mode:?}");
            // No two fit: nothing is merged, and one piece alone never is.
            assert!(plan(&ten, mode, 39_999, &limits).is_empty(), "{mode:?}");
        }
        assert_eq!(plan(&ten, Mode::Pair, u64::MAX, &limits), [0, 1]);
        assert!(plan(&ten[..7], Mode::Tiers, u64::MAX, &limits).is_empty());
        // A piece that fits with none before it is passed over; later ones are taken.
        let mut mixed = ten.clone();
        mixed[1].length = 60_000;
        let chosen = plan(&mixed, Mode::Any, 70_000, &limits);
        assert_eq!(chosen, [0, 2, 3]);
        assert!(sum(&mixed, &chosen) <= 70_000);
        // A piece near the bound does not keep the ones after it from being merged.
        let mut first = ten.clone();
        first[0].length = 60_000;
        for mode in [Mode::Tiers, Mode::Any] {
            assert_eq!(plan(&first, mode, 70_000, &limits), [1, 2, 3], "{mode:?}");
        }
        // Documents and words: what would pass a ceiling of one piece is not merged.
        let full: Vec<_> = (0..10).map(|_| piece(20_000, 30, 400, 0)).collect();
        let chosen = plan(&full, Mode::Any, u64::MAX, &limits);
        assert_eq!(chosen, [0, 1], "two pieces of 400 words fit under 1,000");
        let many: Vec<_> = (0..10).map(|_| piece(20_000, 30, 10, 0)).collect();
        assert_eq!(plan(&many, Mode::Any, u64::MAX, &limits), [0, 1, 2]);
        let alone: Vec<_> = (0..10).map(|_| piece(20_000, 60, 10, 0)).collect();
        assert!(plan(&alone, Mode::Any, u64::MAX, &limits).is_empty());
        // Every plan of a seeded stream of pieces keeps the bound.
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..500 {
            let held: Vec<_> = (0..next() % 30)
                .map(|_| piece(next() % 3_000_000, 1 + next() % 40, 1 + next() % 300, 0))
                .collect();
            let bound = next() % 4_000_000;
            for mode in [Mode::Tiers, Mode::Any, Mode::Pair] {
                let chosen = plan(&held, mode, bound, &limits);
                assert!(chosen.is_empty() || chosen.len() >= 2);
                assert!(sum(&held, &chosen) <= bound, "{mode:?} {bound} {chosen:?}");
                let total = |f: fn(&Held) -> u64| chosen.iter().map(|i| f(&held[*i])).sum::<u64>();
                assert!(total(|h| h.documents) <= 100 && total(|h| h.terms) <= 1_000);
            }
        }
        Ok(())
    }
    #[test]
    fn a_piece_marked_by_half_is_written_again_alone() -> Result<()> {
        let limits = Limits::default();
        let mut held: Vec<_> = (0..10).map(|_| piece(20_000, 10, 50, 0)).collect();
        held[4].marked = 4;
        assert_eq!(plan(&held, Mode::Any, u64::MAX, &limits).len(), 8);
        held[4].marked = 5;
        for (mode, bound) in [(Mode::Tiers, u64::MAX), (Mode::Any, 1), (Mode::Pair, 0)] {
            assert_eq!(plan(&held, mode, bound, &limits), [4], "{mode:?}");
        }
        Ok(())
    }
    /// Files taken out are looked for together: a folder of 40,000 opened every word piece for
    /// every one of them, and a slow computer was busy with it for many minutes.
    #[test]
    fn many_removed_files_read_each_piece_a_bounded_number_of_times() -> Result<()> {
        use jsr_store::disk::Disk;
        let disk = Arc::new(MemoryDisk::new());
        let mut w = Writer::open(disk.clone(), jsr_store::Options::default())?;
        let identity = |n: u32| format!("identity-{n:06}").into_bytes();
        for piece in 0..3u32 {
            let documents: Vec<_> = (0..2_000)
                .map(|n| jsr_wordindex::Document {
                    identity: identity(piece * 1_500 + n),
                    name: Vec::new(),
                    body: Vec::new(),
                })
                .collect();
            let mut bytes = Vec::new();
            jsr_wordindex::build(&documents, &mut bytes, Limits::default()).map_err(word_error)?;
            w.add_piece(&format!("words-{piece}"), &bytes)?;
        }
        w.commit()?;
        let mut staged = StagedMarks::default();
        for n in (0..5_000).rev() {
            staged.retire(&identity(n));
        }
        staged.retire(b"in no piece");
        let before = disk.stats()?.read_calls;
        staged.write(&mut w)?;
        let read = disk.stats()?.read_calls - before;
        w.commit()?;
        // A file in two pieces is marked in both.
        for (piece, count) in [(0, 2_000), (1, 2_000), (2, 2_000)] {
            assert_eq!(marked(w.reader(), &format!("words-{piece}"))?, count);
        }
        assert!(read < 2_000, "{read} reads for 5,000 removed files");
        Ok(())
    }
    #[test]
    fn a_mark_is_one_bit_of_its_block_and_is_counted_once() -> Result<()> {
        let disk = Arc::new(MemoryDisk::new());
        let mut w = Writer::open(disk, jsr_store::Options::default())?;
        let mut staged = StagedMarks::default();
        for document in [0, 9, 4_096 + 9, 3 * 4_096 + 4_095, 9] {
            staged.mark(w.reader(), "words-7", document)?;
        }
        staged.write(&mut w)?;
        w.commit()?;
        let rows = w.reader().range(Some(b"d"), Some(b"e"), 100)?;
        let key = |block: u8| [b"dwords-7\0\0\0\0".as_slice(), &[block]].concat();
        assert_eq!(
            rows.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(),
            [key(0), key(1), key(3)]
        );
        let row = |bits: &[(usize, u8)]| {
            let mut row = vec![0u8; 512];
            for (byte, bit) in bits {
                row[*byte] |= 1 << bit;
            }
            row
        };
        // Document 0: bit 0 of byte 0. Document 9: bit 1 of byte 1. The last of a block: bit
        // 7 of byte 511.
        assert_eq!(rows[0].1, row(&[(0, 0), (1, 1)]));
        assert_eq!(rows[1].1, row(&[(1, 1)]));
        assert_eq!(rows[2].1, row(&[(511, 7)]));
        assert_eq!(
            w.reader().get(b"nwords-7")?,
            Some(4u64.to_le_bytes().to_vec())
        );
        // Marked again in a later commit: the row is read, the bit stays, the count too.
        let mut staged = StagedMarks::default();
        staged.mark(w.reader(), "words-7", 9)?;
        staged.mark(w.reader(), "words-7", 10)?;
        staged.write(&mut w)?;
        w.commit()?;
        let marks = PieceMarks::load(w.reader(), "words-7")?;
        assert_eq!(marks.count, 5);
        assert_eq!(marked(w.reader(), "words-7")?, 5);
        assert!(marks.has(9) && marks.has(10) && !marks.has(11) && marks.has(16_383));
        assert!(marks.beyond(16_383) && !marks.beyond(16_384));
        Ok(())
    }
    fn small() -> Options {
        Options {
            small: true,
            commit_every: 3,
            walk_batch: 7,
            now: Some(10_000_000_000),
            ..Options::default()
        }
    }
    #[test]
    fn no_merge_fails_on_a_ceiling_of_a_piece() -> Result<()> {
        // More documents than one piece of the small driver may hold.
        let disk = Arc::new(MemoryDisk::new());
        let options = Options {
            commit_every: 50,
            walk_batch: 500,
            ..small()
        };
        let mut e = Engine::on_disk(disk.clone(), options)?;
        let source = GeneratedSource {
            files: 1_100,
            changed: 0,
        };
        e.run(&[PathBuf::from("root")], &source, &mut std::io::sink())?;
        let pieces = held(e.writer.reader())?;
        let ceiling = u64::from(small().merge_limits().documents);
        assert!(pieces.len() >= 2, "{pieces:?}");
        assert!(pieces.iter().all(|h| h.documents <= ceiling), "{pieces:?}");
        assert_eq!(pieces.iter().map(|h| h.documents).sum::<u64>(), 1_100);
        while e.upkeep()? {}
        let ix = Index::reader(jsr_store::Reader::open(disk, small().store())?)?;
        ix.check()?;
        assert_eq!(ix.search("generated", 10)?.len(), 10);
        Ok(())
    }
    /// Files of which every third one changes with the round, so that the pieces of three
    /// documents each get one mark and stay.
    struct Thirds {
        files: u64,
        round: i128,
    }
    impl crate::Source for Thirds {
        fn events(
            &self,
            _: &crate::Folder,
            _: &Options,
        ) -> Result<Box<dyn Iterator<Item = Result<crate::SourceEvent>> + '_>> {
            Ok(Box::new((0..self.files).map(|n| {
                Ok(crate::SourceEvent::File(crate::SourceFile {
                    path: format!("{n:04}.txt").into_bytes(),
                    size: 20,
                    mtime: if n.is_multiple_of(3) { self.round } else { 1 },
                }))
            })))
        }
        fn open(&self, _: &crate::Folder, path: &[u8]) -> std::io::Result<crate::Input> {
            let n: u64 = String::from_utf8_lossy(&path[..4])
                .parse()
                .map_err(|_| std::io::ErrorKind::InvalidInput)?;
            let round = if n.is_multiple_of(3) { self.round } else { 1 };
            Ok(crate::Input::Generated(
                format!("file{n:04} round{round:07}").into_bytes(),
            ))
        }
    }
    #[test]
    fn a_search_holds_the_marks_of_a_few_pieces() -> Result<()> {
        let disk = Arc::new(MemoryDisk::new());
        let mut e = Engine::on_disk(
            disk.clone(),
            Options {
                piece_merge_bytes: 1,
                ..small()
            },
        )?;
        for round in [1, 2] {
            let source = Thirds { files: 30, round };
            e.run(&[PathBuf::from("root")], &source, &mut std::io::sink())?;
        }
        let ix = Index::reader(jsr_store::Reader::open(disk, small().store())?)?;
        ix.check()?;
        let with_marks = held(&ix.reader)?.iter().filter(|h| h.marked > 0).count();
        assert!(
            with_marks > MarksCache::PIECES,
            "{with_marks} pieces with marks"
        );
        assert_eq!(ix.search("round0000002", 100)?.len(), 10);
        assert_eq!(ix.search("round0000001", 100)?.len(), 20);
        assert_eq!(ix.marks_held(), MarksCache::PIECES);
        Ok(())
    }
    /// Files of many words each, so that a merged piece is far longer than the channel holds.
    struct Wordy {
        files: u64,
    }
    impl crate::Source for Wordy {
        fn events(
            &self,
            _: &crate::Folder,
            _: &Options,
        ) -> Result<Box<dyn Iterator<Item = Result<crate::SourceEvent>> + '_>> {
            Ok(Box::new((0..self.files).map(|n| {
                Ok(crate::SourceEvent::File(crate::SourceFile {
                    path: format!("{n:04}.txt").into_bytes(),
                    size: 20,
                    mtime: 1,
                }))
            })))
        }
        fn open(&self, _: &crate::Folder, path: &[u8]) -> std::io::Result<crate::Input> {
            let n: u64 = String::from_utf8_lossy(&path[..4])
                .parse()
                .map_err(|_| std::io::ErrorKind::InvalidInput)?;
            let words: Vec<String> = (0..300).map(|i| format!("wordy{n:04}x{i:04}")).collect();
            Ok(crate::Input::Generated(words.join(" ").into_bytes()))
        }
    }
    #[test]
    fn a_full_disk_during_a_merge_says_the_disk_is_full() -> Result<()> {
        let base = MemoryDisk::new();
        let options = Options {
            piece_merge_bytes: 1,
            ..small()
        };
        let mut e = Engine::on_disk(Arc::new(base.clone()), options)?;
        e.run(
            &[PathBuf::from("root")],
            &Wordy { files: 60 },
            &mut std::io::sink(),
        )?;
        drop(e);
        let merge = |at: usize| -> Result<(Result<Option<u64>>, Vec<&'static str>)> {
            let disk = base.fork()?;
            let mut w = Writer::open(Arc::new(disk.clone()), small().store())?;
            disk.arm(at, jsr_store::memory::Fault::Full)?;
            let merged = merge_one(
                &mut w,
                Arc::new(disk.clone()),
                small().store(),
                Mode::Any,
                u64::MAX,
                Limits::default(),
            );
            Ok((merged, disk.trace()?))
        };
        // A whole merge and its disk's steps; then a full disk at some of its writes.
        let (whole, trace) = merge(usize::MAX)?;
        assert!(whole?.is_some());
        let writes: Vec<usize> = (0..trace.len())
            .filter(|i| matches!(trace[*i], "create" | "append" | "link"))
            .collect();
        let mut seen = Vec::new();
        for at in writes.iter().step_by(writes.len().div_ceil(40).max(1)) {
            if let Err(error) = merge(*at)?.0 {
                seen.push(error.to_string());
            }
        }
        assert!(seen.len() > 3, "{seen:?}");
        for error in &seen {
            assert!(error.contains("full"), "{error}");
        }
        Ok(())
    }
}
