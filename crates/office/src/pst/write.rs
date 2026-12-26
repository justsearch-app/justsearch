//! Writes small Outlook data files for tests: messages with their properties, attachments
//! and attached messages, in the layout [MS-PST] gives, with B-trees of several levels when
//! there are many messages.
//! Included by path in the tests of jsr-extract as well.
pub enum Value {
    Int(u32),
    Bytes(u16, Vec<u8>),
    Time(u64),
    /// An attached message: kept in the attachment's subnode `nid`.
    Message(Box<Message>),
}
#[derive(Default)]
pub struct Message {
    pub properties: Vec<(u16, Value)>,
    pub attachments: Vec<Message>,
}
pub fn unicode(s: &str) -> Value {
    Value::Bytes(
        super::UNICODE,
        s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    )
}

pub struct Writer {
    pub out: Vec<u8>,
    bbt: Vec<(u64, u64, u16)>,
    next: u64,
    pub permute: bool,
    /// Equal values are written once and referred to again, as a hostile file may do.
    pub shared: bool,
    written: std::collections::HashMap<Vec<u8>, u64>,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn new() -> Self {
        Self {
            out: vec![0; 1024],
            bbt: Vec::new(),
            next: 4,
            permute: true,
            shared: false,
            written: std::collections::HashMap::new(),
        }
    }
    fn pad(&mut self, to: usize) {
        while !self.out.len().is_multiple_of(to) {
            self.out.push(0);
        }
    }
    pub fn block(&mut self, data: &[u8], internal: bool) -> u64 {
        let bid = self.next | if internal { 2 } else { 0 };
        self.next += 4;
        self.pad(64);
        let ib = self.out.len() as u64;
        if self.permute && !internal {
            let mut encode = [0u8; 256];
            for (i, &d) in super::PERMUTE_DECODE.iter().enumerate() {
                encode[usize::from(d)] = i as u8;
            }
            self.out
                .extend(data.iter().map(|&b| encode[usize::from(b)]));
        } else {
            self.out.extend_from_slice(data);
        }
        let whole = (data.len() + 16).div_ceil(64) * 64;
        self.out.resize(ib as usize + whole - 16, 0);
        self.out.extend((data.len() as u16).to_le_bytes());
        self.out.extend([0; 6]);
        self.out.extend(bid.to_le_bytes());
        self.bbt.push((bid, ib, data.len() as u16));
        bid
    }
    /// Data of any size: one block, or an XBLOCK of blocks.
    pub fn stream(&mut self, data: &[u8]) -> u64 {
        if self.shared
            && let Some(&bid) = self.written.get(data)
        {
            return bid;
        }
        let bid = if data.len() <= 8176 {
            self.block(data, false)
        } else {
            let ids: Vec<u64> = data.chunks(8176).map(|c| self.block(c, false)).collect();
            let xblock = |w: &mut Self, ids: &[u64], level: u8, total: usize| {
                let mut x = vec![1, level];
                x.extend((ids.len() as u16).to_le_bytes());
                x.extend((total as u32).to_le_bytes());
                for id in ids {
                    x.extend(id.to_le_bytes());
                }
                w.block(&x, true)
            };
            if ids.len() <= 1021 {
                xblock(self, &ids, 1, data.len())
            } else {
                let inner: Vec<u64> = ids
                    .chunks(1021)
                    .zip(data.chunks(1021 * 8176))
                    .map(|(c, d)| xblock(self, c, 1, d.len()))
                    .collect();
                xblock(self, &inner, 2, data.len())
            }
        };
        if self.shared {
            self.written.insert(data.to_vec(), bid);
        }
        bid
    }
    /// A property context and its subnodes: (data, subnodes).
    pub fn message(&mut self, m: &Message) -> (u64, u64) {
        let mut subs: Vec<(u64, u64, u64)> = Vec::new();
        let mut allocs: Vec<Vec<u8>> = vec![Vec::new(), Vec::new()];
        let mut records = Vec::new();
        let mut sorted: Vec<&(u16, Value)> = m.properties.iter().collect();
        sorted.sort_by_key(|p| p.0);
        for (id, v) in sorted {
            let (ty, hnid) = match v {
                Value::Int(n) => (super::INTEGER32, *n),
                Value::Time(t) => {
                    allocs.push(t.to_le_bytes().to_vec());
                    (super::TIME, (allocs.len() as u32) << 5)
                }
                Value::Bytes(ty, b) if b.len() <= 1024 => {
                    allocs.push(b.clone());
                    (*ty, (allocs.len() as u32) << 5)
                }
                Value::Bytes(ty, b) => {
                    let nid = ((subs.len() as u64 + 1) << 5) | 0x1F;
                    let data = self.stream(b);
                    subs.push((nid, data, 0));
                    (*ty, nid as u32)
                }
                Value::Message(inner) => {
                    let nid = ((subs.len() as u64 + 1) << 5) | 0x1F;
                    let (data, sub) = self.message(inner);
                    subs.push((nid, data, sub));
                    allocs.push([(nid as u32).to_le_bytes(), 0u32.to_le_bytes()].concat());
                    (super::OBJECT, (allocs.len() as u32) << 5)
                }
            };
            records.extend(id.to_le_bytes());
            records.extend(ty.to_le_bytes());
            records.extend(hnid.to_le_bytes());
        }
        for (n, a) in m.attachments.iter().enumerate() {
            let (data, sub) = self.message(a);
            subs.push((((n as u64 + 1) << 5) | 0x05, data, sub));
        }
        allocs[0] = vec![0xB5, 2, 6, 0];
        allocs[0].extend(if records.is_empty() { 0u32 } else { 2 << 5 }.to_le_bytes());
        allocs[1] = records;
        let mut block = vec![0u8; 12];
        let mut starts = Vec::new();
        for a in &allocs {
            starts.push(block.len() as u16);
            block.extend(a);
        }
        starts.push(block.len() as u16);
        if block.len() % 2 == 1 {
            block.push(0);
        }
        let map = block.len() as u16;
        block[..2].copy_from_slice(&map.to_le_bytes());
        block[2] = 0xEC;
        block[3] = 0xBC;
        block[4..8].copy_from_slice(&(1u32 << 5).to_le_bytes());
        block.extend((allocs.len() as u16).to_le_bytes());
        block.extend(0u16.to_le_bytes());
        for s in starts {
            block.extend(s.to_le_bytes());
        }
        let data = self.block(&block, false);
        let sub = if subs.is_empty() {
            0
        } else {
            subs.sort_by_key(|s| s.0);
            let mut sl = vec![2, 0];
            sl.extend((subs.len() as u16).to_le_bytes());
            sl.extend([0; 4]);
            for (nid, d, s) in subs {
                sl.extend(nid.to_le_bytes());
                sl.extend(d.to_le_bytes());
                sl.extend(s.to_le_bytes());
            }
            self.block(&sl, true)
        };
        (data, sub)
    }
    /// A B-tree of pages over sorted leaf entries; its root's (bid, ib).
    fn tree(&mut self, entries: Vec<(u64, Vec<u8>)>, ptype: u8) -> (u64, u64) {
        let size = entries.first().map_or(24, |e| e.1.len());
        let mut level = 0u8;
        let mut items = entries;
        loop {
            let per = 488 / if level == 0 { size } else { 24 };
            let mut up = Vec::new();
            for chunk in items.chunks(per.max(1)) {
                self.pad(512);
                let ib = self.out.len() as u64;
                let bid = self.next;
                self.next += 4;
                let mut page = vec![0u8; 512];
                let mut at = 0;
                for (_, e) in chunk {
                    page[at..at + e.len()].copy_from_slice(e);
                    at += e.len();
                }
                page[488] = chunk.len() as u8;
                page[489] = per as u8;
                page[490] = if level == 0 { size as u8 } else { 24 };
                page[491] = level;
                page[496] = ptype;
                page[497] = ptype;
                page[504..512].copy_from_slice(&bid.to_le_bytes());
                self.out.extend(page);
                let key = chunk.first().map_or(0, |c| c.0);
                up.push((
                    key,
                    [key, bid, ib]
                        .iter()
                        .flat_map(|v| v.to_le_bytes())
                        .collect(),
                ));
            }
            if up.len() == 1 {
                let e: &Vec<u8> = &up[0].1;
                let bid = u64::from_le_bytes(e[8..16].try_into().unwrap());
                let ib = u64::from_le_bytes(e[16..24].try_into().unwrap());
                return (bid, ib);
            }
            items = up;
            level += 1;
        }
    }
    /// The finished file: messages as nodes of one folder.
    pub fn finish(self, messages: &[Message]) -> Vec<u8> {
        self.finish_locked(messages, None)
    }
    /// The finished file, its message store locked with a password's checksum when given.
    pub fn finish_locked(mut self, messages: &[Message], password: Option<u32>) -> Vec<u8> {
        let mut nodes = Vec::new();
        let store = Message {
            properties: password
                .map(|crc| (0x67FF, Value::Int(crc)))
                .into_iter()
                .chain([(0x3001, unicode("Outlook"))])
                .collect(),
            attachments: Vec::new(),
        };
        let (data, sub) = self.message(&store);
        let mut e = Vec::new();
        e.extend(0x21u64.to_le_bytes());
        e.extend(data.to_le_bytes());
        e.extend(sub.to_le_bytes());
        e.extend([0; 8]);
        nodes.push((0x21, e));
        for (n, m) in messages.iter().enumerate() {
            let (data, sub) = self.message(m);
            let nid = ((0x10000 + n as u64) << 5) | 0x04;
            let mut e = Vec::new();
            e.extend(nid.to_le_bytes());
            e.extend(data.to_le_bytes());
            e.extend(sub.to_le_bytes());
            e.extend(0x8082u32.to_le_bytes());
            e.extend([0; 4]);
            nodes.push((nid, e));
        }
        let nbt = self.tree(nodes, 0x81);
        let mut blocks: Vec<(u64, Vec<u8>)> = self
            .bbt
            .iter()
            .map(|&(bid, ib, cb)| {
                let mut e = Vec::new();
                e.extend(bid.to_le_bytes());
                e.extend(ib.to_le_bytes());
                e.extend(cb.to_le_bytes());
                e.extend(1u16.to_le_bytes());
                e.extend([0; 4]);
                (bid, e)
            })
            .collect();
        blocks.sort_by_key(|b| b.0);
        let bbt = self.tree(blocks, 0x80);
        let h = &mut self.out;
        h[..4].copy_from_slice(b"!BDN");
        h[8..10].copy_from_slice(b"SM");
        h[10..12].copy_from_slice(&23u16.to_le_bytes());
        h[216..224].copy_from_slice(&nbt.0.to_le_bytes());
        h[224..232].copy_from_slice(&nbt.1.to_le_bytes());
        h[232..240].copy_from_slice(&bbt.0.to_le_bytes());
        h[240..248].copy_from_slice(&bbt.1.to_le_bytes());
        h[513] = u8::from(self.permute);
        self.out
    }
}
