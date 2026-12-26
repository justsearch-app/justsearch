use crate::{DocumentInfo, Limits, Piece, ReadAt, Result, Sink, invalid};
const MAGIC: &[u8; 8] = b"JSRWI003";
const FOOTER: u64 = 28;
const SLOT: u64 = 20;
const BLOCK: u32 = 128;
const ENTRY: u64 = 24;
const DESCRIPTORS: u64 = 60;

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut v = i as u32;
        let mut bit = 0;
        while bit < 8 {
            v = (v >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(v & 1));
            bit += 1;
        }
        table[i] = v;
        i += 1;
    }
    table
}
const CRC: [u32; 256] = crc_table();
fn update(mut crc: u32, bytes: &[u8]) -> u32 {
    for byte in bytes {
        crc = (crc >> 8) ^ CRC[((crc ^ u32::from(*byte)) & 255) as usize];
    }
    crc
}
fn crc(bytes: &[u8]) -> u32 {
    !update(!0, bytes)
}
fn raw(source: &dyn ReadAt, limits: Limits, at: u64, out: &mut [u8]) -> Result<()> {
    if at
        .checked_add(out.len() as u64)
        .is_none_or(|end| end > source.len())
    {
        return Err(invalid("read outside piece"));
    }
    let mut at = at;
    for chunk in out.chunks_mut(limits.io_bytes) {
        source.read_at(at, chunk)?;
        at += chunk.len() as u64;
    }
    Ok(())
}
fn n32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
fn n64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
        bytes[at + 4],
        bytes[at + 5],
        bytes[at + 6],
        bytes[at + 7],
    ])
}
fn verified(bytes: &[u8]) -> Result<()> {
    if bytes.len() < 4 || crc(&bytes[..bytes.len() - 4]) != n32(bytes, bytes.len() - 4) {
        return Err(invalid("checksum"));
    }
    Ok(())
}
fn length_bytes(documents: u32) -> u64 {
    u64::from(documents) * 8 + u64::from(documents.div_ceil(BLOCK)) * 4
}
pub(crate) fn open(source: &dyn ReadAt, limits: Limits) -> Result<Piece<'_>> {
    limits.validate()?;
    let size = source.len();
    if !(8 + FOOTER..=limits.piece_bytes).contains(&size) {
        return Err(invalid("piece size bound"));
    }
    let mut magic = [0; 8];
    raw(source, limits, 0, &mut magic)?;
    if &magic != MAGIC
        && !crate::plant("word-read-form-unchecked")
        && !(&magic == b"JSRWI002" && crate::plant("word-old-form-accepted"))
    {
        if &magic[..5] == b"JSRWI" && magic[5..].iter().all(u8::is_ascii_digit) {
            return Err(if &magic > MAGIC {
                crate::Error::NewerForm
            } else {
                crate::Error::AnotherForm
            });
        }
        return Err(invalid("magic or version"));
    }
    let mut footer = [0; FOOTER as usize];
    raw(source, limits, size - FOOTER, &mut footer)?;
    verified(&footer)?;
    let (doc_table, term_table) = (n64(&footer, 0), n64(&footer, 8));
    let (documents, terms) = (n32(&footer, 16), n32(&footer, 20));
    if documents > limits.documents
        || terms > limits.terms
        || doc_table < 8 + length_bytes(documents)
        || doc_table.checked_add(u64::from(documents) * SLOT) != Some(term_table)
        || term_table.checked_add(u64::from(terms) * SLOT) != Some(size - FOOTER)
    {
        return Err(invalid("table bounds"));
    }
    Ok(Piece {
        source,
        limits,
        doc_table,
        term_table,
        documents,
        terms,
    })
}
fn slot(piece: &Piece<'_>, table: u64, id: u32, count: u32) -> Result<(u64, u64)> {
    if id >= count {
        return Err(invalid("table index"));
    }
    let mut bytes = [0; SLOT as usize];
    raw(
        piece.source,
        piece.limits,
        table + u64::from(id) * SLOT,
        &mut bytes,
    )?;
    verified(&bytes)?;
    let (start, end) = (n64(&bytes, 0), n64(&bytes, 8));
    if start < 8 || start >= end || end > piece.doc_table - length_bytes(piece.documents) {
        return Err(invalid("record range"));
    }
    Ok((start, end))
}
fn frame(piece: &Piece<'_>, start: u64, end: u64, bound: u64) -> Result<Vec<u8>> {
    if end < start || end - start < 4 || end - start > bound {
        return Err(invalid("frame bound"));
    }
    let size = usize::try_from(end - start).map_err(|_| invalid("frame size overflow"))?;
    let mut bytes = vec![0; size];
    raw(piece.source, piece.limits, start, &mut bytes)?;
    verified(&bytes)?;
    bytes.truncate(bytes.len() - 4);
    Ok(bytes)
}
pub(crate) fn identity(piece: &Piece<'_>, id: u32) -> Result<Vec<u8>> {
    let (start, end) = slot(piece, piece.doc_table, id, piece.documents)?;
    let mut bytes = frame(
        piece,
        start,
        end,
        u64::from(piece.limits.identity_bytes) + 8,
    )?;
    if bytes.len() < 4 || n32(&bytes, 0) as usize != bytes.len() - 4 {
        return Err(invalid("identity length"));
    }
    bytes.drain(..4);
    Ok(bytes)
}
pub(crate) struct Lengths<'a> {
    piece: Piece<'a>,
    block: Option<u32>,
    bytes: Vec<u8>,
}
impl<'a> Lengths<'a> {
    pub(crate) fn new(piece: &Piece<'a>) -> Self {
        Self {
            piece: *piece,
            block: None,
            bytes: Vec::new(),
        }
    }
    pub(crate) fn get(&mut self, id: u32) -> Result<[u32; 2]> {
        if id >= self.piece.documents {
            return Err(invalid("length index"));
        }
        let block = id / BLOCK;
        if self.block != Some(block) {
            let count = (self.piece.documents - block * BLOCK).min(BLOCK);
            let start = self.piece.doc_table - length_bytes(self.piece.documents)
                + u64::from(block) * (u64::from(BLOCK) * 8 + 4);
            self.bytes = frame(
                &self.piece,
                start,
                start + u64::from(count) * 8 + 4,
                u64::from(BLOCK) * 8 + 4,
            )?;
            // Validate the whole run, including lengths not used by this query.
            if self
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .any(|b| n32(b, 0) > self.piece.limits.field_words)
            {
                return Err(invalid("field length bound"));
            }
            self.block = Some(block);
        }
        let at = (id % BLOCK) as usize * 8;
        Ok([n32(&self.bytes, at), n32(&self.bytes, at + 4)])
    }
}
pub(crate) fn document(piece: &Piece<'_>, id: u32) -> Result<DocumentInfo> {
    Ok(DocumentInfo {
        identity: identity(piece, id)?,
        lengths: Lengths::new(piece).get(id)?,
    })
}
#[derive(Clone, Copy, Default)]
pub(crate) struct List {
    pub(crate) count: u32,
    docs: u64,
    positions: u64,
    directory: u64,
    end: u64,
}
#[derive(Clone)]
pub(crate) struct Term {
    pub(crate) word: String,
    pub(crate) lists: [List; 2],
}
/// A bounded, checksummed key frame. Speculative dictionary comparisons
/// need only this frame; selected terms must also verify their descriptors.
pub(crate) struct TermHead<'a> {
    pub(crate) word: &'a str,
    postings: u64,
    end: u64,
}
pub(crate) fn term_head<'a>(
    piece: &Piece<'_>,
    id: u32,
    scratch: &'a mut Vec<u8>,
) -> Result<TermHead<'a>> {
    let (start, end) = slot(piece, piece.term_table, id, piece.terms)?;
    if end - start < DESCRIPTORS + 8 {
        return Err(invalid("term size"));
    }
    let mut size = [0; 4];
    raw(piece.source, piece.limits, start, &mut size)?;
    let size = n32(&size, 0);
    if size == 0
        || size > piece.limits.word_bytes
        || u64::from(size) + 8 > end - start - DESCRIPTORS
    {
        return Err(invalid("word bound"));
    }
    let n = usize::try_from(u64::from(size) + 8).map_err(|_| invalid("word size overflow"))?;
    scratch.resize(n, 0);
    raw(piece.source, piece.limits, start, scratch)?;
    verified(scratch)?;
    let word = std::str::from_utf8(&scratch[4..n - 4]).map_err(|_| invalid("word is not UTF-8"))?;
    Ok(TermHead {
        word,
        postings: start + u64::from(size) + 8,
        end,
    })
}
pub(crate) fn term_lists(piece: &Piece<'_>, head: &TermHead<'_>) -> Result<[List; 2]> {
    let end = head.end;
    let tail = frame(piece, end - DESCRIPTORS, end, DESCRIPTORS)?;
    let mut lists = [List::default(); 2];
    for (i, list) in lists.iter_mut().enumerate() {
        let at = i * 28;
        *list = List {
            count: n32(&tail, at),
            docs: n64(&tail, at + 4),
            positions: n64(&tail, at + 12),
            directory: n64(&tail, at + 20),
            end: if i == 0 {
                n64(&tail, 32)
            } else {
                end - DESCRIPTORS
            },
        };
        if list.count > piece.documents
            || list.docs > list.positions
            || list.positions > list.directory
            || list.directory > list.end
            || list
                .directory
                .checked_add(u64::from(list.count.div_ceil(BLOCK)) * ENTRY)
                != Some(list.end)
            || list.positions - list.docs
                < u64::from(list.count) * 2 + u64::from(list.count.div_ceil(BLOCK)) * 4
            || (list.count == 0
                && (list.docs != list.positions || list.positions != list.directory))
            || list.directory - list.positions
                < u64::from(list.count) + u64::from(list.count.div_ceil(BLOCK)) * 4
        {
            return Err(invalid("list bounds"));
        }
    }
    if lists[0].docs != head.postings || lists.iter().all(|l| l.count == 0) {
        return Err(invalid("term layout"));
    }
    Ok(lists)
}
pub(crate) fn term(piece: &Piece<'_>, id: u32) -> Result<Term> {
    let mut scratch = Vec::new();
    let head = term_head(piece, id, &mut scratch)?;
    let lists = term_lists(piece, &head)?;
    Ok(Term {
        word: head.word.to_owned(),
        lists,
    })
}
pub(crate) fn find_term(piece: &Piece<'_>, word: &str) -> Result<Option<Term>> {
    let (mut lo, mut hi) = (0, piece.terms);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let t = term(piece, mid)?;
        match t.word.as_str().cmp(word) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => return Ok(Some(t)),
        }
    }
    Ok(None)
}
#[derive(Clone, Copy, Default)]
struct Entry {
    last: u32,
    docs: u64,
    positions: u64,
}
fn var(bytes: &[u8], at: &mut usize) -> Result<u32> {
    let mut value = 0u32;
    for shift in (0..35).step_by(7) {
        let byte = *bytes
            .get(*at)
            .ok_or_else(|| invalid("truncated variable integer"))?;
        *at += 1;
        if shift == 28 && byte > 15 {
            return Err(invalid("variable integer overflow"));
        }
        value |= u32::from(byte & 127) << shift;
        if byte < 128 {
            if shift > 0 && byte == 0 {
                return Err(invalid("noncanonical variable integer"));
            }
            return Ok(value);
        }
    }
    Err(invalid("variable integer overflow"))
}
fn put(mut value: u32, bytes: &mut Vec<u8>) {
    while value >= 128 {
        bytes.push((value as u8 & 127) | 128);
        value >>= 7;
    }
    bytes.push(value as u8);
}
/// One decoded document block and 32 directory entries, independent of list length.
pub(crate) struct Cursor<'a> {
    piece: Piece<'a>,
    list: List,
    window: u32,
    entries: Vec<Entry>,
    block: Option<u32>,
    rows: Vec<(u32, u32)>,
    at: usize,
    position_block: Option<u32>,
    position_input: Option<PositionReader<'a>>,
    position_at: usize,
}
impl<'a> Cursor<'a> {
    pub(crate) fn new(piece: &Piece<'a>, list: List) -> Self {
        Self {
            piece: *piece,
            list,
            window: u32::MAX,
            entries: Vec::new(),
            block: None,
            rows: Vec::new(),
            at: 0,
            position_block: None,
            position_input: None,
            position_at: 0,
        }
    }
    fn entry(&mut self, block: u32) -> Result<Entry> {
        let blocks = self.list.count.div_ceil(BLOCK);
        if block >= blocks {
            return Err(invalid("block index"));
        }
        let window = block / 32 * 32;
        if self.window != window {
            let count = (blocks - window).min(32);
            let mut bytes = vec![0; count as usize * ENTRY as usize];
            raw(
                self.piece.source,
                self.piece.limits,
                self.list.directory + u64::from(window) * ENTRY,
                &mut bytes,
            )?;
            self.entries.clear();
            for (i, b) in bytes.as_chunks::<{ ENTRY as usize }>().0.iter().enumerate() {
                verified(b)?;
                let e = Entry {
                    last: n32(b, 0),
                    docs: n64(b, 4),
                    positions: n64(b, 12),
                };
                let index = window + i as u32;
                if e.last >= self.piece.documents
                    || e.docs <= self.list.docs
                    || e.docs > self.list.positions
                    || e.positions <= self.list.positions
                    || e.positions > self.list.directory
                    || (index + 1 == blocks
                        && (e.docs != self.list.positions || e.positions != self.list.directory))
                    || self.entries.last().is_some_and(|p: &Entry| {
                        p.last >= e.last || p.docs >= e.docs || p.positions >= e.positions
                    })
                {
                    return Err(invalid("directory bounds or order"));
                }
                self.entries.push(e);
            }
            self.window = window;
        }
        self.entries
            .get((block - window) as usize)
            .copied()
            .ok_or_else(|| invalid("directory entry"))
    }
    fn load(&mut self, block: u32) -> Result<()> {
        let e = self.entry(block)?;
        let previous = if block == 0 {
            Entry {
                last: 0,
                docs: self.list.docs,
                positions: self.list.positions,
            }
        } else {
            self.entry(block - 1)?
        };
        if block > 0
            && (previous.last >= e.last
                || previous.docs >= e.docs
                || previous.positions >= e.positions)
        {
            return Err(invalid("block order"));
        }
        let bytes = frame(
            &self.piece,
            previous.docs,
            e.docs,
            u64::from(BLOCK) * 10 + 4,
        )?;
        let count = (self.list.count - block * BLOCK).min(BLOCK);
        let mut at = 0;
        let mut doc = 0u32;
        self.rows.clear();
        for i in 0..count {
            let delta = var(&bytes, &mut at)?;
            if i > 0 && delta == 0 {
                return Err(invalid("document order"));
            }
            doc = doc
                .checked_add(delta)
                .ok_or_else(|| invalid("document overflow"))?;
            let count = var(&bytes, &mut at)?;
            if doc >= self.piece.documents
                || (block > 0 && doc <= previous.last)
                || count == 0
                || count > self.piece.limits.field_words
            {
                return Err(invalid("posting bound"));
            }
            self.rows.push((doc, count));
        }
        if at != bytes.len() || doc != e.last {
            return Err(invalid("document block layout"));
        }
        self.block = Some(block);
        self.at = 0;
        Ok(())
    }
    pub(crate) fn head(&self) -> Option<(u32, u32)> {
        self.rows.get(self.at).copied()
    }
    pub(crate) fn seek(&mut self, target: u32) -> Result<Option<(u32, u32)>> {
        if self.list.count == 0
            || self
                .block
                .is_some_and(|b| b >= self.list.count.div_ceil(BLOCK))
        {
            return Ok(None);
        }
        // Selection, scoring and phrase checks often ask for the same
        // posting; scans usually ask for the following one. Keep the general
        // search for jumps (including a backwards seek inside the block).
        if let Some(row) = self.head() {
            if row.0 == target {
                return Ok(Some(row));
            }
            if row.0 < target && self.rows.get(self.at + 1).is_some_and(|p| p.0 >= target) {
                self.at += 1;
                return Ok(self.head());
            }
        }
        if self.block.is_none() || self.rows.last().is_none_or(|p| p.0 < target) {
            let blocks = self.list.count.div_ceil(BLOCK);
            let mut lo = self.block.map_or(0, |b| b + 1);
            // Sequential scans read directories in runs; sparse seeks use binary search.
            let mut hi = blocks;
            if lo < hi && self.entry(lo)?.last < target {
                lo += 1;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if self.entry(mid)?.last < target {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
            }
            if lo == blocks {
                self.rows.clear();
                self.at = 0;
                self.block = Some(blocks);
                return Ok(None);
            }
            self.load(lo)?;
        }
        self.at = self.rows.partition_point(|p| p.0 < target);
        Ok(self.head())
    }
    pub(crate) fn next(&mut self) -> Result<Option<(u32, u32)>> {
        match self.head() {
            Some((doc, _)) => self.seek(doc + 1),
            None if self.block.is_none() => self.seek(0),
            None => Ok(None),
        }
    }
    pub(crate) fn positions(&mut self, doc: u32) -> Result<Vec<u32>> {
        self.read_positions(doc, true)
    }
    // Merge and full check consume every position before returning success; they can
    // verify the CRC at the end, without a preliminary pass over the frame.
    pub(crate) fn all_positions(&mut self, doc: u32) -> Result<Vec<u32>> {
        self.read_positions(doc, false)
    }
    fn read_positions(&mut self, doc: u32, verify_first: bool) -> Result<Vec<u32>> {
        if self.seek(doc)?.is_none_or(|p| p.0 != doc) {
            return Ok(Vec::new());
        }
        let block = self.block.ok_or_else(|| invalid("missing block"))?;
        if self.position_block != Some(block)
            || self.position_at > self.at
            || crate::plant("repeat-position-frame-check")
        {
            // The piece is immutable. Check the directory and frame bounds
            // when starting this frame, not for each document inside it.
            let e = self.entry(block)?;
            let start = if block == 0 {
                self.list.positions
            } else {
                self.entry(block - 1)?.positions
            };
            let count: u64 = self.rows.iter().map(|p| u64::from(p.1)).sum();
            if e.positions < start + 4
                || e.positions - start - 4 < count
                || e.positions - start - 4 > count * 5
            {
                return Err(invalid("position block bound"));
            }
            // Verify the entire position frame before returning any of it. Subsequent
            // decoding uses the immutable source, one document at a time.
            if verify_first {
                let mut at = start;
                let mut checksum = !0;
                let mut bytes = [0; 4096];
                while at < e.positions - 4 {
                    let n = (e.positions - 4 - at).min(bytes.len() as u64) as usize;
                    raw(self.piece.source, self.piece.limits, at, &mut bytes[..n])?;
                    checksum = update(checksum, &bytes[..n]);
                    at += n as u64;
                }
                let mut expected = [0; 4];
                raw(
                    self.piece.source,
                    self.piece.limits,
                    e.positions - 4,
                    &mut expected,
                )?;
                if n32(&expected, 0) != !checksum {
                    return Err(invalid("position checksum"));
                }
            }
            self.position_input = Some(PositionReader::new(&self.piece, start, e.positions));
            self.position_block = Some(block);
            self.position_at = 0;
        }
        let input = self
            .position_input
            .as_mut()
            .ok_or_else(|| invalid("missing position reader"))?;
        let mut selected = Vec::new();
        for i in self.position_at..=self.at {
            let (id, count) = self.rows[i];
            if id == doc {
                selected.reserve_exact(count as usize);
            }
            let mut pos = 0u32;
            for _ in 0..count {
                pos = pos
                    .checked_add(input.number()?)
                    .ok_or_else(|| invalid("position overflow"))?;
                if id == doc {
                    selected.push(pos);
                }
            }
        }
        self.position_at = self.at + 1;
        if self.position_at == self.rows.len() {
            self.position_input
                .take()
                .ok_or_else(|| invalid("missing position reader"))?
                .finish()?;
        }
        Ok(selected)
    }
}
// Fixed-size buffering, even when a single position block is very large.
struct PositionReader<'a> {
    piece: Piece<'a>,
    pos: u64,
    end: u64,
    buffer: [u8; 4096],
    at: usize,
    len: usize,
    checksum: u32,
}
impl<'a> PositionReader<'a> {
    fn new(piece: &Piece<'a>, pos: u64, end: u64) -> Self {
        Self {
            piece: *piece,
            pos,
            end,
            buffer: [0; 4096],
            at: 0,
            len: 0,
            checksum: !0,
        }
    }
    fn byte(&mut self) -> Result<u8> {
        if self.at == self.len {
            let n = (self.end - 4 - self.pos).min(self.buffer.len() as u64) as usize;
            if n == 0 {
                return Err(invalid("truncated positions"));
            }
            raw(
                self.piece.source,
                self.piece.limits,
                self.pos,
                &mut self.buffer[..n],
            )?;
            self.checksum = update(self.checksum, &self.buffer[..n]);
            self.pos += n as u64;
            self.at = 0;
            self.len = n;
        }
        let b = self.buffer[self.at];
        self.at += 1;
        Ok(b)
    }
    fn number(&mut self) -> Result<u32> {
        let mut b = [0; 5];
        for i in 0..5 {
            b[i] = self.byte()?;
            if b[i] < 128 {
                return var(&b[..=i], &mut 0);
            }
        }
        Err(invalid("variable integer overflow"))
    }
    fn finish(self) -> Result<()> {
        if self.pos != self.end - 4 || self.at != self.len {
            return Err(invalid("trailing positions"));
        }
        let mut b = [0; 4];
        raw(self.piece.source, self.piece.limits, self.end - 4, &mut b)?;
        if n32(&b, 0) != !self.checksum {
            return Err(invalid("position checksum"));
        }
        Ok(())
    }
}

pub(crate) struct Writer<'a> {
    sink: &'a mut dyn Sink,
    pub(crate) limits: Limits,
    pub(crate) pos: u64,
    checksum: u32,
    // Same 16 bytes per document as the old start/end offset rows: an end is
    // the following start (or documents_end), leaving room for the two lengths.
    docs: Vec<(u64, [u32; 2])>,
    documents_end: u64,
    terms: Vec<(u64, u64)>,
}
impl<'a> Writer<'a> {
    pub(crate) fn new(sink: &'a mut dyn Sink, limits: Limits) -> Result<Self> {
        limits.validate()?;
        let mut w = Self {
            sink,
            limits,
            pos: 0,
            checksum: !0,
            docs: Vec::new(),
            documents_end: 8,
            terms: Vec::new(),
        };
        w.bytes(MAGIC)?;
        w.checksum = !0;
        Ok(w)
    }
    fn bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let end = self
            .pos
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| invalid("output size overflow"))?;
        if end > self.limits.piece_bytes {
            return Err(invalid("output piece bound"));
        }
        for chunk in bytes.chunks(self.limits.io_bytes) {
            self.sink.write(chunk)?;
        }
        self.checksum = update(self.checksum, bytes);
        self.pos = end;
        Ok(())
    }
    fn number(&mut self, n: u32) -> Result<()> {
        self.bytes(&n.to_le_bytes())
    }
    fn seal(&mut self) -> Result<()> {
        let crc = !self.checksum;
        self.number(crc)?;
        self.checksum = !0;
        Ok(())
    }
    fn string(&mut self, b: &[u8], bound: u32) -> Result<()> {
        if b.len() as u64 > u64::from(bound) {
            return Err(invalid("output byte string bound"));
        }
        self.number(b.len() as u32)?;
        self.bytes(b)
    }
    pub(crate) fn document(&mut self, doc: &DocumentInfo) -> Result<()> {
        if self.docs.len() as u64 >= u64::from(self.limits.documents)
            || doc.lengths.iter().any(|n| *n > self.limits.field_words)
        {
            return Err(invalid("output document bound"));
        }
        let start = self.pos;
        self.string(&doc.identity, self.limits.identity_bytes)?;
        self.seal()?;
        self.docs.push((start, doc.lengths));
        self.documents_end = self.pos;
        Ok(())
    }
    pub(crate) fn begin_term(&mut self, word: &str) -> Result<u64> {
        if word.is_empty() || self.terms.len() as u64 >= u64::from(self.limits.terms) {
            return Err(invalid("output term bound"));
        }
        let start = self.pos;
        self.string(word.as_bytes(), self.limits.word_bytes)?;
        self.seal()?;
        Ok(start)
    }
    pub(crate) fn list(
        &mut self,
        mut documents: impl FnMut() -> Result<Option<(u32, u32)>>,
        mut positions: impl FnMut() -> Result<Option<(u32, Vec<u32>)>>,
    ) -> Result<List> {
        let mut list = List {
            docs: self.pos,
            ..List::default()
        };
        let mut directory = Vec::new();
        let mut previous = None;
        loop {
            let mut bytes = Vec::with_capacity(BLOCK as usize * 10);
            let mut doc = 0;
            let mut total = 0u64;
            let mut count = 0;
            for _ in 0..BLOCK {
                let Some((id, n)) = documents()? else {
                    break;
                };
                if previous.is_some_and(|p| p >= id)
                    || id as usize >= self.docs.len()
                    || n == 0
                    || n > self.limits.field_words
                {
                    return Err(invalid("output posting bound or order"));
                }
                put(id - doc, &mut bytes);
                put(n, &mut bytes);
                doc = id;
                previous = Some(id);
                total += u64::from(n);
                count += 1;
            }
            if count == 0 {
                break;
            }
            self.bytes(&bytes)?;
            self.seal()?;
            list.count += count;
            directory.push((
                Entry {
                    last: doc,
                    docs: self.pos,
                    positions: 0,
                },
                total,
            ));
            if count < BLOCK {
                break;
            }
        }
        list.positions = self.pos;
        let mut scratch = Vec::with_capacity(4096);
        for (block, (entry, total)) in directory.iter_mut().enumerate() {
            let mut actual = 0u64;
            let count = (list.count - block as u32 * BLOCK).min(BLOCK);
            for i in 0..count {
                let (doc, values) =
                    positions()?.ok_or_else(|| invalid("missing output positions"))?;
                if values.is_empty()
                    || values.len() as u64 > u64::from(self.limits.field_words)
                    || (i + 1 == count && doc != entry.last)
                {
                    return Err(invalid("output positions bound"));
                }
                actual += values.len() as u64;
                let mut previous = 0;
                for value in values {
                    let delta = value
                        .checked_sub(previous)
                        .ok_or_else(|| invalid("output position order"))?;
                    put(delta, &mut scratch);
                    previous = value;
                    if scratch.len() >= 4096 {
                        self.bytes(&scratch)?;
                        scratch.clear();
                    }
                }
            }
            if actual != *total {
                return Err(invalid("output position count"));
            }
            self.bytes(&scratch)?;
            scratch.clear();
            self.seal()?;
            entry.positions = self.pos;
        }
        if positions()?.is_some() {
            return Err(invalid("extra output positions"));
        }
        list.directory = self.pos;
        for (e, _) in directory {
            self.number(e.last)?;
            self.bytes(&e.docs.to_le_bytes())?;
            self.bytes(&e.positions.to_le_bytes())?;
            self.seal()?;
        }
        list.end = self.pos;
        Ok(list)
    }
    pub(crate) fn end_term(&mut self, start: u64, lists: [List; 2]) -> Result<()> {
        if lists.iter().all(|l| l.count == 0) {
            return Err(invalid("empty output term"));
        }
        for l in lists {
            self.number(l.count)?;
            self.bytes(&l.docs.to_le_bytes())?;
            self.bytes(&l.positions.to_le_bytes())?;
            self.bytes(&l.directory.to_le_bytes())?;
        }
        self.seal()?;
        self.terms.push((start, self.pos));
        Ok(())
    }
    fn offset(&mut self, start: u64, end: u64) -> Result<()> {
        self.bytes(&start.to_le_bytes())?;
        self.bytes(&end.to_le_bytes())?;
        self.seal()
    }
    pub(crate) fn finish(mut self) -> Result<()> {
        let documents = self.docs.len() as u32;
        let terms = self.terms.len() as u32;
        let rows = std::mem::take(&mut self.docs);
        for block in rows.chunks(BLOCK as usize) {
            for (_, lengths) in block {
                for length in lengths {
                    self.number(*length)?;
                }
            }
            self.seal()?;
        }
        let doc_table = self.pos;
        for (i, (start, _)) in rows.iter().enumerate() {
            let end = rows.get(i + 1).map_or(self.documents_end, |row| row.0);
            self.offset(*start, end)?;
        }
        let term_table = self.pos;
        let rows = std::mem::take(&mut self.terms);
        for (start, end) in rows {
            self.offset(start, end)?;
        }
        self.bytes(&doc_table.to_le_bytes())?;
        self.bytes(&term_table.to_le_bytes())?;
        self.number(documents)?;
        self.number(terms)?;
        self.seal()
    }
}
pub(crate) fn check(piece: &Piece<'_>) -> Result<()> {
    let mut previous = None;
    let mut lengths = Vec::new();
    let mut expected = 8;
    let mut table = Lengths::new(piece);
    for id in 0..piece.documents {
        let (start, end) = slot(piece, piece.doc_table, id, piece.documents)?;
        if start != expected {
            return Err(invalid("document layout"));
        }
        expected = end;
        let identity = identity(piece, id)?;
        if previous.as_ref().is_some_and(|p| *p >= identity) {
            return Err(invalid("document order"));
        }
        previous = Some(identity);
        lengths.push((table.get(id)?, [0u64; 2]));
    }
    let mut previous = None;
    for id in 0..piece.terms {
        let (start, end) = slot(piece, piece.term_table, id, piece.terms)?;
        if start != expected {
            return Err(invalid("term layout"));
        }
        expected = end;
        let term = term(piece, id)?;
        if previous.as_ref().is_some_and(|p| *p >= term.word) {
            return Err(invalid("term order"));
        }
        for (field, list) in term.lists.into_iter().enumerate() {
            let mut cursor = Cursor::new(piece, list);
            while let Some((doc, count)) = cursor.next()? {
                let positions = cursor.all_positions(doc)?;
                if positions.len() != count as usize {
                    return Err(invalid("position count"));
                }
                lengths[doc as usize].1[field] += u64::from(count);
            }
        }
        previous = Some(term.word);
    }
    if expected != piece.doc_table - length_bytes(piece.documents)
        || lengths
            .iter()
            .any(|(a, b)| [u64::from(a[0]), u64::from(a[1])] != *b)
    {
        return Err(invalid("layout or exact field lengths"));
    }
    Ok(())
}

#[cfg(test)]
mod dictionary_tests {
    use super::*;
    use std::{cell::Cell, collections::BTreeSet, io};

    struct CountDescriptors<'a> {
        bytes: &'a [u8],
        reads: Cell<usize>,
    }
    impl ReadAt for CountDescriptors<'_> {
        fn len(&self) -> u64 {
            self.bytes.len() as u64
        }
        fn read_at(&self, position: u64, out: &mut [u8]) -> io::Result<()> {
            if out.len() as u64 == DESCRIPTORS {
                self.reads.set(self.reads.get() + 1);
            }
            self.bytes.read_at(position, out)
        }
    }

    #[test]
    fn candidate_comparison_reads_only_matching_descriptors() -> Result<()> {
        let doc = crate::Document {
            identity: vec![1],
            name: (0..64)
                .map(|position| crate::Word {
                    text: format!("word{position:03}"),
                    position,
                })
                .collect(),
            body: Vec::new(),
        };
        let mut bytes = Vec::new();
        crate::build(&[doc], &mut bytes, Limits::default())?;
        let source = CountDescriptors {
            bytes: &bytes,
            reads: Cell::new(0),
        };
        let piece = Piece::open(&source, Limits::default())?;
        let empty = BTreeSet::<u32>::new();
        let wanted = ["another", "word010x", "word023", "word050"];
        let mut budget = 120;
        let view = crate::View {
            piece: &piece,
            dead: &empty,
        };
        assert_eq!(
            crate::unique_live_candidate(&[view], &wanted, &mut budget)?,
            None
        );
        assert!(budget < 112, "more comparisons than matches");
        assert_eq!(source.reads.get(), 2);

        // A genuine match still has to verify its descriptor; so does an
        // exact lookup. Record offsets, words and other matches remain intact.
        let (_, end) = slot(&piece, piece.term_table, 23, piece.terms)?;
        let mut damaged = bytes.clone();
        damaged[(end - DESCRIPTORS) as usize] ^= 1;
        let piece = Piece::open(&damaged, Limits::default())?;
        let view = crate::View {
            piece: &piece,
            dead: &empty,
        };
        assert!(crate::unique_live_candidate(&[view], &["word023"], &mut 120).is_err());
        assert!(find_term(&piece, "word023").is_err());
        assert!(piece.check().is_err());

        let piece = Piece::open(&bytes, Limits::default())?;
        let (start, _) = slot(&piece, piece.term_table, 32, piece.terms)?;
        let mut damaged_key = bytes;
        damaged_key[start as usize + 4] ^= 1;
        let piece = Piece::open(&damaged_key, Limits::default())?;
        let view = crate::View {
            piece: &piece,
            dead: &empty,
        };
        assert!(crate::unique_live_candidate(&[view], &["word023"], &mut 120).is_err());
        Ok(())
    }
}
