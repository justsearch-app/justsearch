//! Outlook data files (.pst) of Outlook 2003 and later ("Unicode" PST, [MS-PST]): the node
//! and block B-trees, data and subnode trees, heaps and property contexts, enough to list the
//! file's folders and messages and to read a message's or attachment's properties. Tables are
//! not read: messages are found as nodes of their own type in the node tree, attachments as
//! subnodes of theirs. The file is read by seeking; only the pages and blocks asked for are
//! read, each checked against its trailer. Files of Outlook 97–2002 ("ANSI") and files with
//! Outlook's "high" encryption are refused with a reason.
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;

use crate::Error;

pub const VERSION: &str = "1";

/// Node types ([MS-PST] 2.2.2.1).
pub const NORMAL_FOLDER: u8 = 0x02;
pub const NORMAL_MESSAGE: u8 = 0x04;
pub const ATTACHMENT: u8 = 0x05;

/// Property types ([MS-OXCDATA] 2.11.1).
pub const STRING8: u16 = 0x001E;
pub const UNICODE: u16 = 0x001F;
pub const BINARY: u16 = 0x0102;
pub const OBJECT: u16 = 0x000D;
pub const INTEGER32: u16 = 0x0003;
pub const TIME: u16 = 0x0040;

/// Deepest B-tree the reader follows; Outlook's are a few levels deep.
const TREE_LEVELS: u8 = 8;
/// Pages kept after reading, so that looking up neighbouring blocks reads each page once.
const PAGE_CACHE: usize = 4096;
/// Blocks in one data tree: an XXBLOCK of XBLOCKs holds at most this many.
const TREE_BLOCKS: usize = 1_064 * 1_064;
/// Subnodes of one node.
const SUBNODES: usize = 100_000;

/// [MS-PST] 5.1: `mpbbI`, the decoding table of `NDB_CRYPT_PERMUTE`.
pub const PERMUTE_DECODE: [u8; 256] = [
    71, 241, 180, 230, 11, 106, 114, 72, 133, 78, 158, 235, 226, 248, 148, 83, 224, 187, 160, 2,
    232, 90, 9, 171, 219, 227, 186, 198, 124, 195, 16, 221, 57, 5, 150, 48, 245, 55, 96, 130, 140,
    201, 19, 74, 107, 29, 243, 251, 143, 38, 151, 202, 145, 23, 1, 196, 50, 45, 110, 49, 149, 255,
    217, 35, 209, 0, 94, 121, 220, 68, 59, 26, 40, 197, 97, 87, 32, 144, 61, 131, 185, 67, 190,
    103, 210, 70, 66, 118, 192, 109, 91, 126, 178, 15, 22, 41, 60, 169, 3, 84, 13, 218, 93, 223,
    246, 183, 199, 98, 205, 141, 6, 211, 105, 92, 134, 214, 20, 247, 165, 102, 117, 172, 177, 233,
    69, 33, 112, 12, 135, 159, 116, 164, 34, 76, 111, 191, 31, 86, 170, 46, 179, 120, 51, 80, 176,
    163, 146, 188, 207, 25, 28, 167, 99, 203, 30, 77, 62, 75, 27, 155, 79, 231, 240, 238, 173, 58,
    181, 89, 4, 234, 64, 85, 37, 81, 229, 122, 137, 56, 104, 82, 123, 252, 39, 174, 215, 189, 250,
    7, 244, 204, 142, 95, 239, 53, 156, 132, 43, 21, 213, 119, 52, 73, 182, 18, 10, 127, 113, 136,
    253, 157, 24, 65, 125, 147, 216, 88, 44, 206, 254, 36, 175, 222, 184, 54, 200, 161, 128, 166,
    153, 152, 168, 47, 14, 129, 101, 115, 228, 194, 162, 138, 212, 225, 17, 208, 8, 139, 42, 242,
    237, 154, 100, 63, 193, 108, 249, 236,
];

/// A node of the node B-tree: a folder, message or other object of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub nid: u32,
    pub data: u64,
    pub sub: u64,
    pub parent: u32,
}

impl Node {
    pub fn kind(&self) -> u8 {
        (self.nid & 0x1F) as u8
    }
}

fn damaged(why: impl Into<String>) -> Error {
    Error::Office("pst", why.into())
}

fn le16(b: &[u8], at: usize) -> Result<u16, Error> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| damaged("a structure ends early"))
}
fn le32(b: &[u8], at: usize) -> Result<u32, Error> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap_or_default()))
        .ok_or_else(|| damaged("a structure ends early"))
}
fn le64(b: &[u8], at: usize) -> Result<u64, Error> {
    b.get(at..at + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap_or_default()))
        .ok_or_else(|| damaged("a structure ends early"))
}

pub struct Pst<R> {
    file: R,
    size: u64,
    permute: bool,
    nbt: (u64, u64),
    bbt: (u64, u64),
    pages: HashMap<u64, Box<[u8; 512]>>,
    deadline: Option<Instant>,
    /// Bytes of blocks read so far, and the most allowed.
    pub read: u64,
    max_read: u64,
}

impl<R: Read + Seek> Pst<R> {
    /// Opens a file; `max_read` bounds the bytes of blocks read in all.
    pub fn open(mut file: R, deadline: Option<Instant>, max_read: u64) -> Result<Self, Error> {
        let size = file.seek(SeekFrom::End(0))?;
        file.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; 564];
        let n = read_up_to(&mut file, &mut header)?;
        if n < 24 || &header[..4] != b"!BDN" {
            return Err(damaged("not an Outlook data file"));
        }
        if &header[8..10] != b"SM" {
            return Err(damaged(
                "an offline Outlook folder file (.ost); only .pst files are read",
            ));
        }
        let version = le16(&header, 10)?;
        if (version == 14 || version == 15) && !crate::hidden::plant("pst-older-read") {
            return Err(damaged(
                "an Outlook 97–2002 file; only files of Outlook 2003 and later are read",
            ));
        }
        if version != 23 {
            return Err(damaged(format!("an unknown file version ({version})")));
        }
        if n < 514 {
            return Err(damaged("the header ends early"));
        }
        let permute = match header[513] {
            0 => false,
            1 => true,
            2 => {
                return Err(damaged(
                    "it uses Outlook's high encryption, which is not read",
                ));
            }
            other => return Err(damaged(format!("an unknown encryption ({other})"))),
        };
        // ROOT at 180: dwReserved, ibFileEof, ibAMapLast, cbAMapFree, cbPMapFree, BREFNBT, BREFBBT.
        let nbt = (le64(&header, 216)?, le64(&header, 224)?);
        let bbt = (le64(&header, 232)?, le64(&header, 240)?);
        Ok(Self {
            file,
            size,
            permute,
            nbt,
            bbt,
            pages: HashMap::new(),
            deadline,
            read: 0,
            max_read,
        })
    }

    fn time(&self) -> Result<(), Error> {
        match self.deadline {
            Some(d) if Instant::now() >= d => Err(Error::TimeLimit),
            _ => Ok(()),
        }
    }

    fn at(&mut self, ib: u64, buf: &mut [u8]) -> Result<(), Error> {
        let end = ib
            .checked_add(buf.len() as u64)
            .filter(|&end| end <= self.size)
            .ok_or_else(|| damaged("a reference points past the end of the file"))?;
        let _ = end;
        self.file.seek(SeekFrom::Start(ib))?;
        // A file cut short is damaged; any other fault (a file another program holds) is a
        // circumstance, kept as `Error::Io` so that the file is tried again later.
        self.file.read_exact(buf).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof
                || crate::hidden::plant("pst-held-as-damaged")
            {
                damaged("the file ends early")
            } else {
                Error::Io(e)
            }
        })
    }

    /// A B-tree page of type `ptype` (0x80 blocks, 0x81 nodes), checked against its trailer.
    fn page(&mut self, bid: u64, ib: u64, ptype: u8) -> Result<[u8; 512], Error> {
        self.time()?;
        if let Some(p) = self.pages.get(&ib) {
            return Ok(**p);
        }
        let mut page = [0u8; 512];
        self.at(ib, &mut page)?;
        if page[496] != ptype || page[497] != ptype || le64(&page, 504)? & !1 != bid & !1 {
            return Err(damaged("a tree page does not match its reference"));
        }
        if self.pages.len() >= PAGE_CACHE {
            self.pages.clear();
        }
        self.pages.insert(ib, Box::new(page));
        Ok(page)
    }

    /// Every entry of a tree's leaves, in key order, `f` called with each (32 bytes for nodes, 24
    /// for blocks). Stops early when `f` returns `false`.
    fn leaves(
        &mut self,
        root: (u64, u64),
        ptype: u8,
        f: &mut dyn FnMut(&[u8]) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        let mut todo = vec![(root, None::<u8>)];
        let mut pages = 0u64;
        while let Some(((bid, ib), level)) = todo.pop() {
            pages += 1;
            if pages > self.size / 512 + 1 {
                return Err(damaged("a tree refers to itself"));
            }
            let page = self.page(bid, ib, ptype)?;
            let (count, size, at) = (page[488] as usize, page[490] as usize, page[491]);
            if level.is_some_and(|l| l != at) || at >= TREE_LEVELS || size == 0 {
                return Err(damaged("a tree page has the wrong level"));
            }
            if count * size > 488 {
                return Err(damaged("a tree page holds too many entries"));
            }
            let entries = &page[..count * size];
            if at > 0 {
                if size < 24 {
                    return Err(damaged("a tree page has short entries"));
                }
                for e in entries.chunks_exact(size).rev() {
                    todo.push(((le64(e, 8)?, le64(e, 16)?), Some(at - 1)));
                }
            } else {
                for e in entries.chunks_exact(size) {
                    if !f(e)? {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }

    /// The nodes of the given types, at most `max`; `true` with them when there were more.
    pub fn nodes(&mut self, types: &[u8], max: usize) -> Result<(Vec<Node>, bool), Error> {
        let mut nodes = Vec::new();
        let mut more = false;
        let root = self.nbt;
        self.leaves(root, 0x81, &mut |e| {
            if e.len() < 32 {
                return Err(damaged("a node entry is short"));
            }
            let node = Node {
                nid: le64(e, 0)? as u32,
                data: le64(e, 8)?,
                sub: le64(e, 16)?,
                parent: le32(e, 24)?,
            };
            if types.contains(&node.kind()) {
                if nodes.len() >= max {
                    more = true;
                    return Ok(false);
                }
                nodes.push(node);
            }
            Ok(true)
        })?;
        Ok((nodes, more))
    }

    /// Whether the file is locked with a password in Outlook (`PidTagPstPassword` of the
    /// message store). The lock is Outlook's own; the data is not encrypted by it, but a file
    /// its owner locked is not read.
    pub fn password(&mut self) -> Result<bool, Error> {
        const MESSAGE_STORE: u32 = 0x21;
        let mut store = None;
        let root = self.nbt;
        self.leaves(root, 0x81, &mut |e| {
            if e.len() >= 24 && le64(e, 0)? as u32 == MESSAGE_STORE {
                store = Some((le64(e, 8)?, le64(e, 16)?));
                return Ok(false);
            }
            Ok(true)
        })?;
        let Some((data, sub)) = store else {
            return Ok(false);
        };
        let p = self.properties(data, sub, 1 << 20)?;
        Ok(p.integer(0x67FF).is_some_and(|crc| crc != 0)
            && !crate::hidden::plant("pst-password-ignored"))
    }

    /// Where a block lies and its size, from the block B-tree.
    fn locate(&mut self, bid: u64) -> Result<(u64, u16), Error> {
        let key = bid & !1;
        let (mut at_bid, mut at_ib) = self.bbt;
        let mut level = None;
        for _ in 0..=TREE_LEVELS {
            let page = self.page(at_bid, at_ib, 0x80)?;
            let (count, size, at) = (page[488] as usize, page[490] as usize, page[491]);
            if level.is_some_and(|l| l != at) || size < 24 || count * size > 488 {
                return Err(damaged("a block tree page is malformed"));
            }
            let entries: Vec<&[u8]> = page[..count * size].chunks_exact(size).collect();
            if at == 0 {
                for e in entries {
                    if le64(e, 0)? & !1 == key {
                        return Ok((le64(e, 8)?, le16(e, 16)?));
                    }
                }
                return Err(damaged("a block is missing"));
            }
            // The last entry whose key is not above the one asked for.
            let mut next = None;
            for e in entries {
                if le64(e, 0)? & !1 <= key {
                    next = Some((le64(e, 8)?, le64(e, 16)?));
                } else {
                    break;
                }
            }
            (at_bid, at_ib) = next.ok_or_else(|| damaged("a block is missing"))?;
            level = Some(at - 1);
        }
        Err(damaged("the block tree is too deep"))
    }

    /// A block's bytes, decoded when the file encodes them, checked against its trailer.
    pub fn block(&mut self, bid: u64) -> Result<Vec<u8>, Error> {
        self.time()?;
        let (ib, cb) = self.locate(bid)?;
        self.read = self.read.saturating_add(u64::from(cb));
        if self.read > self.max_read {
            return Err(Error::TooLarge("pst bytes read"));
        }
        let whole = (usize::from(cb) + 16).div_ceil(64) * 64;
        let mut bytes = vec![0u8; whole];
        self.at(ib, &mut bytes)?;
        let trailer = &bytes[whole - 16..];
        if le16(trailer, 0)? != cb || le64(trailer, 8)? & !1 != bid & !1 {
            return Err(damaged("a block does not match its reference"));
        }
        bytes.truncate(usize::from(cb));
        // Internal blocks (trees) are never encoded.
        if self.permute && bid & 2 == 0 {
            for b in &mut bytes {
                *b = PERMUTE_DECODE[usize::from(*b)];
            }
        }
        Ok(bytes)
    }

    /// The data blocks of a node's data, in order (a heap's allocations refer to them by
    /// position); their sizes summed at most `max` bytes.
    pub fn blocks(&mut self, bid: u64, max: u64) -> Result<Vec<Vec<u8>>, Error> {
        if bid == 0 {
            return Ok(Vec::new());
        }
        let first = self.block(bid)?;
        if bid & 2 == 0 {
            if first.len() as u64 > max {
                return Err(Error::TooLarge("pst value"));
            }
            return Ok(vec![first]);
        }
        // The tree says its whole size first: one too large is refused before its blocks.
        if u64::from(le32(&first, 4)?) > max {
            return Err(Error::TooLarge("pst value"));
        }
        let mut ids = Vec::new();
        self.tree_ids(&first, &mut ids, 2)?;
        let mut out = Vec::with_capacity(ids.len());
        let mut total = 0u64;
        for id in ids {
            if id & 2 != 0 {
                return Err(damaged("a data tree holds a tree where data belongs"));
            }
            let b = self.block(id)?;
            total += b.len() as u64;
            if total > max {
                return Err(Error::TooLarge("pst value"));
            }
            out.push(b);
        }
        Ok(out)
    }

    fn tree_ids(&mut self, block: &[u8], ids: &mut Vec<u64>, levels: u8) -> Result<(), Error> {
        if block.len() < 8 || block[0] != 1 || block[1] == 0 || block[1] > levels {
            return Err(damaged("a data tree is malformed"));
        }
        let count = usize::from(le16(block, 2)?);
        let list = block
            .get(8..8 + count * 8)
            .ok_or_else(|| damaged("a data tree ends early"))?;
        for e in list.as_chunks::<8>().0.iter() {
            let id = le64(e, 0)?;
            if block[1] == 2 {
                if id & 2 == 0 {
                    return Err(damaged("a data tree is malformed"));
                }
                let inner = self.block(id)?;
                self.tree_ids(&inner, ids, 1)?;
            } else {
                ids.push(id);
            }
            if ids.len() > TREE_BLOCKS {
                return Err(damaged("a data tree is too large"));
            }
        }
        Ok(())
    }

    /// A node's subnodes: local id to (data, subnodes).
    pub fn subnodes(&mut self, bid: u64) -> Result<HashMap<u32, (u64, u64)>, Error> {
        let mut map = HashMap::new();
        if bid != 0 {
            self.subnode_block(bid, &mut map, 2)?;
        }
        Ok(map)
    }

    fn subnode_block(
        &mut self,
        bid: u64,
        map: &mut HashMap<u32, (u64, u64)>,
        levels: u8,
    ) -> Result<(), Error> {
        let b = self.block(bid)?;
        if b.len() < 8 || b[0] != 2 || b[1] >= levels {
            return Err(damaged("a subnode tree is malformed"));
        }
        let count = usize::from(le16(&b, 2)?);
        let size = if b[1] == 0 { 24 } else { 16 };
        let list = b
            .get(8..8 + count * size)
            .ok_or_else(|| damaged("a subnode tree ends early"))?;
        for e in list.chunks_exact(size) {
            if b[1] == 0 {
                map.insert(le64(e, 0)? as u32, (le64(e, 8)?, le64(e, 16)?));
                if map.len() > SUBNODES {
                    return Err(damaged("too many subnodes"));
                }
            } else {
                self.subnode_block(le64(e, 8)?, map, 1)?;
            }
        }
        Ok(())
    }

    /// A property context: a node's data read as a heap holding a tree of properties.
    pub fn properties(&mut self, data: u64, sub: u64, max: u64) -> Result<Properties, Error> {
        let blocks = self.blocks(data, max)?;
        let sub = self.subnodes(sub)?;
        let heap = Heap { blocks };
        let first = heap
            .blocks
            .first()
            .ok_or_else(|| damaged("an object is empty"))?;
        if first.len() < 12 || first[2] != 0xEC || first[3] != 0xBC {
            return Err(damaged("an object is not a property list"));
        }
        let header = heap.get(le32(first, 4)?)?;
        if header.len() < 8 || header[0] != 0xB5 || header[1] != 2 || header[2] != 6 {
            return Err(damaged("a property list has an unexpected form"));
        }
        let levels = header[3];
        let values = heap.values(le32(header, 4)?, levels)?;
        Ok(Properties { heap, sub, values })
    }

    /// The bytes of a property of variable size (or of eight-byte fixed size), at most `max`.
    pub fn value(&mut self, p: &Properties, id: u16, max: u64) -> Result<Option<Vec<u8>>, Error> {
        let Some(&(_, hnid)) = p.values.get(&id) else {
            return Ok(None);
        };
        if hnid == 0 {
            return Ok(Some(Vec::new()));
        }
        if hnid & 0x1F == 0 {
            let v = p.heap.get(hnid)?;
            if v.len() as u64 > max {
                return Err(Error::TooLarge("pst value"));
            }
            return Ok(Some(v.to_vec()));
        }
        let Some(&(data, _)) = p.sub.get(&hnid) else {
            return Err(damaged("a value's subnode is missing"));
        };
        Ok(Some(self.blocks(data, max)?.concat()))
    }

    /// The properties of an attachment or embedded message held in subnode `nid` of `p`.
    pub fn sub_properties(
        &mut self,
        p: &Properties,
        nid: u32,
        max: u64,
    ) -> Result<Properties, Error> {
        let &(data, sub) = p
            .sub
            .get(&nid)
            .ok_or_else(|| damaged("a subnode is missing"))?;
        self.properties(data, sub, max)
    }
}

fn read_up_to<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<usize, Error> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

pub struct Heap {
    blocks: Vec<Vec<u8>>,
}

impl Heap {
    fn get(&self, hid: u32) -> Result<&[u8], Error> {
        let index = ((hid >> 5) & 0x7FF) as usize;
        let block = self
            .blocks
            .get((hid >> 16) as usize)
            .ok_or_else(|| damaged("a heap reference points past its blocks"))?;
        let map = usize::from(le16(block, 0)?);
        let count = usize::from(le16(block, map)?);
        if index == 0 || index > count {
            return Err(damaged("a heap reference is out of range"));
        }
        let start = usize::from(le16(block, map + 4 + (index - 1) * 2)?);
        let end = usize::from(le16(block, map + 4 + index * 2)?);
        block
            .get(start..end)
            .ok_or_else(|| damaged("a heap item lies outside its block"))
    }

    /// The records of the property tree under `root`: each property's type and value.
    fn values(&self, root: u32, levels: u8) -> Result<HashMap<u16, (u16, u32)>, Error> {
        let mut values = HashMap::new();
        let mut todo = vec![(root, levels)];
        let mut seen = 0usize;
        while let Some((hid, level)) = todo.pop() {
            if hid == 0 {
                continue;
            }
            seen += 1;
            if seen > 65_536 {
                return Err(damaged("a property list refers to itself"));
            }
            let records = self.get(hid)?;
            if level > 0 {
                for r in records.as_chunks::<6>().0.iter() {
                    todo.push((le32(r, 2)?, level - 1));
                }
                // Branches naming one item again and again would grow it to gigabytes.
                if todo.len() > 65_536 && !crate::hidden::plant("pst-list-unbounded") {
                    return Err(damaged("a property list names too many branches"));
                }
            } else {
                for r in records.as_chunks::<8>().0.iter() {
                    values.insert(le16(r, 0)?, (le16(r, 2)?, le32(r, 4)?));
                }
            }
        }
        Ok(values)
    }
}

pub struct Properties {
    heap: Heap,
    sub: HashMap<u32, (u64, u64)>,
    values: HashMap<u16, (u16, u32)>,
}

impl Properties {
    pub fn kind(&self, id: u16) -> Option<u16> {
        self.values.get(&id).map(|v| v.0)
    }
    /// A value kept in the property's own record (types of at most four bytes).
    pub fn integer(&self, id: u16) -> Option<u32> {
        self.values
            .get(&id)
            .filter(|v| matches!(v.0, INTEGER32 | 0x0002 | 0x000B))
            .map(|v| v.1)
    }
    /// The local ids of subnodes of type `kind` (attachments), in id order.
    pub fn subnodes_of(&self, kind: u8) -> Vec<u32> {
        if crate::hidden::plant("pst-attachments-unread") {
            return Vec::new();
        }
        let mut ids: Vec<u32> = self
            .sub
            .keys()
            .copied()
            .filter(|n| (n & 0x1F) as u8 == kind)
            .collect();
        ids.sort_unstable();
        ids
    }
    /// A subnode's data and subnodes.
    pub fn subnode(&self, nid: u32) -> Option<(u64, u64)> {
        self.sub.get(&nid).copied()
    }
    /// The subnode an object property (an attached message) is kept in.
    pub fn object(&self, id: u16) -> Result<Option<u32>, Error> {
        match self.values.get(&id) {
            Some(&(OBJECT, hid)) if hid & 0x1F == 0 && hid != 0 => {
                Ok(Some(le32(self.heap.get(hid)?, 0)?))
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod write;

#[cfg(test)]
mod tests {
    use super::write::{Message, Value, Writer, unicode};
    use super::*;
    use std::io::Cursor;

    /// The file the reading tests of `jsr` use (`crates/jsr/tests/data/outlook.pst`).
    pub(crate) fn sample() -> Vec<u8> {
        let mail = |subject: &str, from: &str, day: u64, body: &str| Message {
            properties: vec![
                (0x001A, unicode("IPM.Note")),
                (0x0037, unicode(&format!("\u{1}\u{1}{subject}"))),
                (0x0C1A, unicode(from)),
                (
                    0x5D01,
                    unicode(&format!(
                        "{}@example.org",
                        from.to_lowercase().replace(' ', ".")
                    )),
                ),
                (0x0E04, unicode("Jonas Weber")),
                // Days since 1601 at noon, in 100 ns.
                (0x0E06, Value::Time((day * 86_400 + 43_200) * 10_000_000)),
                (0x1016, Value::Int(1)),
                (0x1000, unicode(body)),
            ],
            attachments: Vec::new(),
        };
        // 2023-03-14 and 2023-03-15 (days from 1601-01-01; 1970 is day 134,774).
        let mut first = mail(
            "Heizungswartung",
            "Anna Berger",
            154_204,
            "Der Techniker kommt am Donnerstag.\r\nBitte den Keller aufschließen.",
        );
        let mut second = mail(
            "Re: Heizungswartung",
            "Jonas Weber",
            154_205,
            "Schlüssel liegt unter der Fußmatte.",
        );
        // Written at half past midnight in Berlin: the last day before in UTC.
        second.properties.retain(|p| p.0 != 0x0E06);
        second.properties.extend([
            (
                0x0E06,
                Value::Time((154_204 * 86_400 + 84_600) * 10_000_000),
            ),
            (
                0x007D,
                unicode("Received: by mx.example.org\r\nDate: Wed, 15 Mar 2023 00:30:00 +0100\r\n"),
            ),
        ]);
        first.attachments.push(Message {
            properties: vec![
                (0x3705, Value::Int(1)),
                (0x3707, unicode("Angebot Brenner.txt")),
                (0x370E, unicode("text/plain")),
                (
                    0x3701,
                    Value::Bytes(
                        BINARY,
                        format!(
                            "Angebot für den Brennertausch: 4.380 Euro.\n{}",
                            "Zeile mit Füllwörtern. ".repeat(400)
                        )
                        .into_bytes(),
                    ),
                ),
            ],
            attachments: Vec::new(),
        });
        let forwarded = mail(
            "Zählerstand",
            "Stadtwerke Nord",
            154_180,
            "Ihr Zählerstand vom Februar: 48213 kWh.",
        );
        second.attachments.push(Message {
            properties: vec![
                (0x3705, Value::Int(5)),
                (0x3707, unicode("Zählerstand")),
                (0x3701, Value::Message(Box::new(forwarded))),
            ],
            attachments: Vec::new(),
        });
        Writer::new().finish(&[first, second])
    }

    fn strings(p: &mut Pst<Cursor<Vec<u8>>>, props: &Properties, id: u16) -> Option<String> {
        let v = p.value(props, id, 1 << 20).unwrap()?;
        let units: Vec<u16> = v
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }

    #[test]
    fn messages_attachments_and_attached_messages_are_found_through_their_trees() {
        let bytes = sample();
        let mut p = Pst::open(Cursor::new(bytes), None, u64::MAX).unwrap();
        let (nodes, more) = p.nodes(&[NORMAL_MESSAGE], 10).unwrap();
        assert_eq!((nodes.len(), more), (2, false));
        let first = p.properties(nodes[0].data, nodes[0].sub, 1 << 20).unwrap();
        assert_eq!(
            strings(&mut p, &first, 0x0C1A).as_deref(),
            Some("Anna Berger")
        );
        let ids = first.subnodes_of(ATTACHMENT);
        assert_eq!(ids.len(), 1);
        let a = p.sub_properties(&first, ids[0], 1 << 20).unwrap();
        // Over 8,176 bytes: kept in a subnode as a tree of blocks.
        let data = p.value(&a, 0x3701, 1 << 20).unwrap().unwrap();
        assert!(data.len() > 8176 && data.starts_with("Angebot für".as_bytes()));
        assert!(matches!(p.value(&a, 0x3701, 100), Err(Error::TooLarge(_))));
        let second = p.properties(nodes[1].data, nodes[1].sub, 1 << 20).unwrap();
        let a = p
            .sub_properties(&second, second.subnodes_of(ATTACHMENT)[0], 1 << 20)
            .unwrap();
        let (data, sub) = a.subnode(a.object(0x3701).unwrap().unwrap()).unwrap();
        let inner = p.properties(data, sub, 1 << 20).unwrap();
        assert_eq!(
            strings(&mut p, &inner, 0x0C1A).as_deref(),
            Some("Stadtwerke Nord")
        );
        // The bytes as written are encoded: the body is not in the file as it reads.
        let raw = sample();
        let body: Vec<u8> = "Fußmatte"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(!raw.windows(body.len()).any(|w| w == body));
    }

    #[test]
    fn many_messages_are_listed_through_trees_of_several_levels_and_bounded() {
        let messages: Vec<Message> = (0..700)
            .map(|n| Message {
                properties: vec![(0x0037, unicode(&format!("Nachricht {n}")))],
                attachments: Vec::new(),
            })
            .collect();
        let mut w = Writer::new();
        w.permute = false;
        let bytes = w.finish(&messages);
        let mut p = Pst::open(Cursor::new(bytes), None, u64::MAX).unwrap();
        let (nodes, more) = p.nodes(&[NORMAL_MESSAGE], 1000).unwrap();
        assert_eq!((nodes.len(), more), (700, false));
        let last = p
            .properties(nodes[699].data, nodes[699].sub, 1 << 20)
            .unwrap();
        assert_eq!(
            strings(&mut p, &last, 0x0037).as_deref(),
            Some("Nachricht 699")
        );
        let (nodes, more) = p.nodes(&[NORMAL_MESSAGE], 100).unwrap();
        assert_eq!((nodes.len(), more), (100, true));
        // The bytes read in all are bounded.
        let bytes = Writer::new().finish(&messages);
        let mut p = Pst::open(Cursor::new(bytes), None, 2_000).unwrap();
        let (nodes, _) = p.nodes(&[NORMAL_MESSAGE], 1000).unwrap();
        let read: Result<Vec<_>, _> = nodes
            .iter()
            .map(|n| p.properties(n.data, n.sub, 1 << 20))
            .collect();
        assert!(matches!(read, Err(Error::TooLarge(_))));
    }

    #[test]
    fn a_property_tree_whose_branches_name_one_item_again_and_again_ends_early() {
        // One block: its map's place, an item of 1,000 branches that all name that item, the map.
        let mut block = vec![0u8; 4];
        for _ in 0..1_000 {
            block.extend_from_slice(&[0, 0, 0x20, 0, 0, 0]);
        }
        let end = block.len() as u16;
        block[..2].copy_from_slice(&end.to_le_bytes());
        for v in [1u16, 0, 4, end] {
            block.extend_from_slice(&v.to_le_bytes());
        }
        let heap = Heap {
            blocks: vec![block],
        };
        let refused = heap.values(0x20, 255).unwrap_err().to_string();
        assert!(refused.contains("too many branches"), "{refused}");
    }

    #[test]
    fn damaged_older_and_encrypted_files_say_why() {
        let good = sample();
        let reason = |bytes: Vec<u8>| -> String {
            let read = || -> Result<(), Error> {
                let mut p = Pst::open(Cursor::new(bytes), None, u64::MAX)?;
                let (nodes, _) = p.nodes(&[NORMAL_MESSAGE], 10)?;
                for n in nodes {
                    let props = p.properties(n.data, n.sub, 1 << 20)?;
                    for a in props.subnodes_of(ATTACHMENT) {
                        let a = p.sub_properties(&props, a, 1 << 20)?;
                        p.value(&a, 0x3701, 1 << 20)?;
                    }
                }
                Ok(())
            };
            read().map_or_else(|e| e.to_string(), |()| "read".into())
        };
        assert_eq!(reason(good.clone()), "read");
        let mut ansi = good.clone();
        ansi[10] = 14;
        assert!(reason(ansi).contains("Outlook 97–2002"));
        let mut high = good.clone();
        high[513] = 2;
        assert!(reason(high).contains("high encryption"));
        assert!(reason(b"!BDN\0\0\0\0SM".to_vec()).contains("not a readable pst"));
        assert!(reason(b"PK\x03\x04".to_vec()).contains("not an Outlook data file"));
        // Cut short, every block and page beyond the cut is missing.
        for cut in [1024, good.len() / 2, good.len() - 600] {
            assert!(
                reason(good[..cut].to_vec()).contains("not a readable pst"),
                "{cut}"
            );
        }
        // A changed byte anywhere either reads or says the file is damaged: never a panic.
        for at in (1024..good.len()).step_by(97) {
            let mut bad = good.clone();
            bad[at] ^= 0x5A;
            let r = reason(bad);
            assert!(
                r == "read" || r.starts_with("not a readable pst") || r.contains("limit"),
                "{at}: {r}"
            );
        }
        // A tree page naming itself as its own child.
        let mut looped = good.clone();
        let nbt_ib = u64::from_le_bytes(good[224..232].try_into().unwrap()) as usize;
        let nbt_bid = u64::from_le_bytes(good[216..224].try_into().unwrap());
        looped[nbt_ib + 491] = 1;
        looped[nbt_ib + 490] = 24;
        looped[nbt_ib + 488] = 1;
        let entry: Vec<u8> = [0u64, nbt_bid, nbt_ib as u64]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        looped[nbt_ib..nbt_ib + 24].copy_from_slice(&entry);
        assert!(reason(looped).contains("not a readable pst"));
    }

    /// A file its owner locked with a password in Outlook.
    pub(crate) fn locked() -> Vec<u8> {
        let note = Message {
            properties: vec![(0x0037, unicode("Kontoauszug Gehalt"))],
            attachments: Vec::new(),
        };
        Writer::new().finish_locked(&[note], Some(0x5EC2_E7A1))
    }

    #[test]
    fn a_file_locked_with_a_password_is_known_as_such() {
        let mut p = Pst::open(Cursor::new(locked()), None, u64::MAX).unwrap();
        assert!(p.password().unwrap());
        let mut p = Pst::open(Cursor::new(sample()), None, u64::MAX).unwrap();
        assert!(!p.password().unwrap());
    }

    #[test]
    fn the_sample_files_of_the_reading_tests_are_written_by_this_writer() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../jsr/tests/data/");
        for (name, bytes) in [("outlook.pst", sample()), ("outlook-locked.pst", locked())] {
            let path = format!("{dir}{name}");
            if std::env::var_os("JSR_WRITE_PST_SAMPLE").is_some() {
                std::fs::write(&path, &bytes).unwrap();
            }
            assert!(std::fs::read(&path).unwrap() == bytes, "{name}");
        }
    }
}
