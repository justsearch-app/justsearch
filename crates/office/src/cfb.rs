//! Compound File Binary Format (MS-CFB). Only requested stream chains are opened.
use crate::binary::{Fault, Result, slice, u16le, u32le, u64le};
use std::collections::{HashMap, HashSet};

pub const MAGIC: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
const FREE: u32 = 0xffffffff;
const END: u32 = 0xfffffffe;
const FAT: u32 = 0xfffffffd;
const DIFAT: u32 = 0xfffffffc;
const MAX_ENTRIES: usize = 100_000;

#[derive(Clone, Copy)]
pub struct Storage(usize);

struct Entry {
    name: Option<Vec<u16>>,
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: u64,
}

impl Entry {
    fn parse(data: &[u8], v3: bool) -> Result<Self> {
        let kind = data[66];
        let len = usize::from(u16le(data, 64)?);
        let name = if matches!(kind, 1 | 2 | 5)
            && (2..=64).contains(&len)
            && len.is_multiple_of(2)
            && u16le(data, len - 2)? == 0
        {
            Some(name_key(crate::binary::wide(&data[..len - 2])))
        } else {
            None
        };
        Ok(Self {
            name,
            kind,
            left: u32le(data, 68)?,
            right: u32le(data, 72)?,
            child: u32le(data, 76)?,
            start: u32le(data, 116)?,
            size: if v3 {
                u64::from(u32le(data, 120)?)
            } else {
                u64le(data, 120)?
            },
        })
    }
}

fn name_key(units: impl Iterator<Item = u16>) -> Vec<u16> {
    units
        .map(|unit| {
            // Greek letters with ypogegrammeni have a simple capital even though
            // Unicode full uppercase expands them to two characters.
            match unit {
                0x1f80..=0x1f87 | 0x1f90..=0x1f97 | 0x1fa0..=0x1fa7 => return unit + 8,
                0x1fb3 | 0x1fc3 | 0x1ff3 => return unit + 9,
                _ => {}
            }
            // CFB compares UTF-16 code units using a one-to-one uppercase mapping.
            if let Some(c) = char::from_u32(u32::from(unit)) {
                let mut upper = c.to_uppercase();
                if let Some(first) = upper.next()
                    && upper.next().is_none()
                    && let Ok(mapped) = u16::try_from(u32::from(first))
                {
                    return mapped;
                }
            }
            unit
        })
        .collect()
}

struct Walk {
    count: usize,
    limit: usize,
    sector_size: usize,
}

impl Walk {
    fn tick(&mut self, mini: bool) -> Result<()> {
        // The budget is in file sectors. Mini-sector walks charge their share of a sector.
        self.count += if mini { 64 } else { self.sector_size };
        if self.count > self.limit * self.sector_size {
            return Err(Fault::Bound("cfb-sectors", self.limit));
        }
        Ok(())
    }

    fn chain(
        &mut self,
        fat: &[u32],
        blocked: &[bool],
        mut id: u32,
        limit: usize,
        mini: bool,
    ) -> Result<Vec<u32>> {
        let mut seen = HashSet::new();
        let mut chain = Vec::new();
        while id != END {
            let n = id as usize;
            if n >= limit || n >= fat.len() {
                return Err(Fault::bad("CFB chain sector out of range"));
            }
            if blocked.get(n) == Some(&true) {
                return Err(Fault::bad("CFB chain overlaps a structure sector"));
            }
            if !seen.insert(id) {
                return Err(Fault::bad("CFB sector chain cycle"));
            }
            self.tick(mini)?;
            chain.push(id);
            id = fat[n];
        }
        Ok(chain)
    }
}

fn sector(data: &[u8], size: usize, id: u32) -> Result<&[u8]> {
    let start = (id as usize)
        .checked_add(1)
        .and_then(|n| n.checked_mul(size))
        .ok_or_else(|| Fault::bad("CFB sector out of range"))?;
    slice(data, start, size).map_err(|_| Fault::bad("CFB sector out of range"))
}

fn chain_size(chain: &[u32], size: usize, len: u64) -> Result<usize> {
    if len > (chain.len() * size) as u64 {
        return Err(Fault::bad("CFB stream size beyond its sector chain"));
    }
    if len.div_ceil(size as u64) < chain.len() as u64 {
        return Err(Fault::bad("CFB chain extends beyond the stream size"));
    }
    Ok(len as usize)
}

struct MiniStream {
    fat: Vec<u32>,
    sectors: Vec<u32>,
    size: usize,
}

pub struct Compound<'a> {
    bytes: &'a [u8],
    size: usize,
    sectors: usize,
    fat: Vec<u32>,
    used: Vec<bool>,
    walk: Walk,
    entries: Vec<Entry>,
    children: HashMap<usize, HashMap<Vec<u16>, usize>>,
    opened: HashSet<usize>,
    mini_start: u32,
    mini_count: usize,
    mini: Option<MiniStream>,
    root: Storage,
    budget: Option<std::rc::Rc<crate::embedding::Budget>>,
}

impl<'a> Compound<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        let header = slice(bytes, 0, 512).map_err(|_| Fault::bad("short CFB header"))?;
        let version = u16le(header, 26)?;
        let size = match (version, u16le(header, 30)?) {
            (3, 9) => 512,
            (4, 12) => 4096,
            _ => return Err(Fault::bad("invalid CFB version or sector shift")),
        };
        let v3 = version == 3;
        let num_dir = u32le(header, 40)? as usize;
        if !header.starts_with(MAGIC)
            || u16le(header, 28)? != 0xfffe
            || u16le(header, 32)? != 6
            || u32le(header, 56)? != 4096
            || (v3 && num_dir != 0)
        {
            return Err(Fault::bad("invalid CFB header or file size"));
        }
        let sectors = (bytes.len() / size).saturating_sub(1);
        let mut walk = Walk {
            count: 0,
            limit: sectors * 4,
            sector_size: size,
        };
        let mut used = vec![false; sectors];
        let fat_count = u32le(header, 44)? as usize;
        let difat_count = u32le(header, 72)? as usize;
        let mini_count = u32le(header, 64)? as usize;
        if fat_count == 0 || fat_count > sectors || difat_count > sectors || mini_count > sectors {
            return Err(Fault::bad(
                "invalid CFB FAT, DIFAT or mini FAT sector count",
            ));
        }
        let mut fat_ids = Vec::with_capacity(fat_count);
        let mut difat_ids = Vec::new();
        let mut add = |id: u32, ids: &mut Vec<u32>, count: usize| -> Result<()> {
            let slot = used
                .get_mut(id as usize)
                .ok_or_else(|| Fault::bad("CFB FAT/DIFAT sector out of range"))?;
            if *slot {
                return Err(Fault::bad("CFB FAT/DIFAT sector cycle or overlap"));
            }
            if ids.len() >= count {
                return Err(Fault::bad("invalid CFB FAT/DIFAT sector count"));
            }
            *slot = true;
            walk.tick(false)?;
            ids.push(id);
            Ok(())
        };
        for raw in header[76..].as_chunks::<4>().0 {
            let id = u32::from_le_bytes(*raw);
            if id != FREE {
                add(id, &mut fat_ids, fat_count)?;
            }
        }
        let mut next = u32le(header, 68)?;
        for _ in 0..difat_count {
            add(next, &mut difat_ids, difat_count)?;
            let block = sector(bytes, size, next)?;
            for raw in block[..size - 4].as_chunks::<4>().0 {
                let id = u32::from_le_bytes(*raw);
                if id != FREE {
                    add(id, &mut fat_ids, fat_count)?;
                }
            }
            next = u32le(block, size - 4)?;
        }
        if fat_ids.len() != fat_count || !matches!(next, END | FREE) {
            return Err(Fault::bad(
                "invalid CFB FAT count or DIFAT chain terminator",
            ));
        }
        let mut fat = Vec::with_capacity(sectors);
        for &id in &fat_ids {
            let block = sector(bytes, size, id)?;
            let remaining = sectors - fat.len();
            fat.extend(
                block
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .take(remaining)
                    .copied()
                    .map(u32::from_le_bytes),
            );
        }
        if fat.len() != sectors
            || fat_ids.iter().any(|&id| fat[id as usize] != FAT)
            || difat_ids.iter().any(|&id| fat[id as usize] != DIFAT)
        {
            return Err(Fault::bad("inconsistent CFB FAT/DIFAT sector markers"));
        }
        let directory = walk.chain(&fat, &used, u32le(header, 48)?, sectors, false)?;
        if directory.is_empty() || (!v3 && directory.len() != num_dir) {
            return Err(Fault::bad("invalid CFB directory sector count"));
        }
        let mut entries = Vec::new();
        for id in directory {
            used[id as usize] = true;
            for raw in sector(bytes, size, id)?.as_chunks::<128>().0 {
                if entries.len() == MAX_ENTRIES {
                    return Err(Fault::Bound("cfb-entries", MAX_ENTRIES));
                }
                entries.push(Entry::parse(raw, v3)?);
            }
        }
        let root = &entries[0];
        // The root is entry zero. Several older writers give it an abbreviated name.
        if root.kind != 5 || root.left != FREE || root.right != FREE {
            return Err(Fault::bad("invalid CFB root directory entry"));
        }
        let mut pending = vec![(0, root.child)];
        let mut seen = vec![false; entries.len()];
        let mut children: HashMap<_, HashMap<_, _>> = HashMap::new();
        while let Some((parent, id)) = pending.pop() {
            if id == FREE {
                continue;
            }
            let n = id as usize;
            let entry = entries
                .get(n)
                .ok_or_else(|| Fault::bad("CFB directory entry out of range"))?;
            if seen[n] {
                return Err(Fault::bad(
                    "CFB directory tree cycle or overlapping siblings",
                ));
            }
            seen[n] = true;
            if !matches!(entry.kind, 1 | 2) {
                return Err(Fault::bad("invalid CFB child directory entry"));
            }
            let name = entry
                .name
                .as_ref()
                .ok_or_else(|| Fault::bad("invalid CFB directory name"))?;
            if children
                .entry(parent)
                .or_default()
                .insert(name.clone(), n)
                .is_some()
            {
                return Err(Fault::bad("duplicate CFB directory name in a storage"));
            }
            pending.push((parent, entry.right));
            pending.push((parent, entry.left));
            if entry.kind == 1 {
                pending.push((n, entry.child));
            }
        }
        Ok(Self {
            bytes,
            size,
            sectors,
            fat,
            used,
            walk,
            entries,
            children,
            opened: HashSet::new(),
            mini_start: u32le(header, 60)?,
            mini_count,
            mini: None,
            root: Storage(0),
            budget: None,
        })
    }

    pub fn root(&self) -> Storage {
        self.root
    }

    pub fn with_storage<T>(
        &mut self,
        root: Storage,
        budget: Option<std::rc::Rc<crate::embedding::Budget>>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let old_root = std::mem::replace(&mut self.root, root);
        let old_budget = std::mem::replace(&mut self.budget, budget);
        let result = f(self);
        self.root = old_root;
        self.budget = old_budget;
        result
    }

    pub fn storages(&self, parent: Storage) -> impl Iterator<Item = String> + '_ {
        self.children
            .get(&parent.0)
            .into_iter()
            .flatten()
            .filter(|&(_, &id)| self.entries[id].kind == 1)
            .map(|(name, _)| String::from_utf16_lossy(name))
    }

    fn child(&self, parent: Storage, name: &str) -> Option<usize> {
        self.children
            .get(&parent.0)?
            .get(&name_key(name.encode_utf16()))
            .copied()
    }

    pub fn storage(&self, parent: Storage, name: &str) -> Option<Storage> {
        self.child(parent, name)
            .filter(|&id| self.entries[id].kind == 1)
            .map(Storage)
    }

    pub fn has_stream(&self, parent: Storage, name: &str) -> bool {
        self.stream_size(parent, name).is_some()
    }

    pub(crate) fn stream_size(&self, parent: Storage, name: &str) -> Option<u64> {
        self.child(parent, name)
            .map(|id| &self.entries[id])
            .filter(|entry| entry.kind == 2)
            .map(|entry| entry.size)
    }

    fn load_mini(&mut self) -> Result<()> {
        if self.mini.is_some() {
            return Ok(());
        }
        let ids = self
            .walk
            .chain(&self.fat, &self.used, self.mini_start, self.sectors, false)?;
        if ids.len() != self.mini_count {
            return Err(Fault::bad("invalid CFB mini FAT chain length"));
        }
        let mut used = self.used.clone();
        for &id in &ids {
            used[id as usize] = true;
        }
        let root = &self.entries[0];
        let sectors = self
            .walk
            .chain(&self.fat, &used, root.start, self.sectors, false)?;
        let size = chain_size(&sectors, self.size, root.size)?;
        for &id in &sectors {
            used[id as usize] = true;
        }
        let mut fat = Vec::new();
        for id in ids {
            let remaining = size.div_ceil(64).saturating_sub(fat.len());
            fat.extend(
                sector(self.bytes, self.size, id)?
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .take(remaining)
                    .copied()
                    .map(u32::from_le_bytes),
            );
        }
        self.used = used;
        self.mini = Some(MiniStream { fat, sectors, size });
        Ok(())
    }

    pub fn open_stream(&mut self, parent: Storage, name: &str) -> Result<Option<Vec<u8>>> {
        let Some(id) = self
            .child(parent, name)
            .filter(|&id| self.entries[id].kind == 2)
        else {
            return Ok(None);
        };
        if !self.opened.insert(id) {
            return Err(Fault::bad(format!("CFB stream {name} opened twice")));
        }
        if let Some(budget) = &self.budget {
            budget
                .charge(self.entries[id].size)
                .map_err(|_| Fault::Bound("embed-bytes", crate::embedding::BYTES as usize))?;
        }
        let bytes = self.read_stream(id).map_err(|e| e.context(name))?;
        #[cfg(feature = "planted")]
        let bytes = if std::env::var("JSR_PLANT").as_deref() == Ok("cfb-change-one-maker")
            && name == "\u{5}SummaryInformation"
        {
            let mut bytes = bytes;
            if let Some(start) = bytes.windows(11).position(|b| b == b"Probe Title") {
                bytes[start] = b'p';
            }
            bytes
        } else {
            bytes
        };
        Ok(Some(bytes))
    }

    fn read_stream(&mut self, id: usize) -> Result<Vec<u8>> {
        let entry = &self.entries[id];
        let (start, len) = (entry.start, entry.size);
        if len == 0 {
            return Ok(Vec::new());
        }
        if len < 4096 {
            self.load_mini()?;
            let mini = self
                .mini
                .as_ref()
                .ok_or_else(|| Fault::bad("missing CFB mini stream"))?;
            let chain = self
                .walk
                .chain(&mini.fat, &[], start, mini.size.div_ceil(64), true)?;
            let len = chain_size(&chain, 64, len)?;
            let mut out = Vec::with_capacity(len);
            for id in chain {
                let offset = id as usize * 64;
                let count = 64.min(len - out.len());
                if offset + count > mini.size {
                    return Err(Fault::bad("CFB mini-sector outside the root mini stream"));
                }
                let block = sector(self.bytes, self.size, mini.sectors[offset / self.size])?;
                out.extend_from_slice(slice(block, offset % self.size, count)?);
            }
            Ok(out)
        } else {
            let chain = self
                .walk
                .chain(&self.fat, &self.used, start, self.sectors, false)?;
            let len = chain_size(&chain, self.size, len)?;
            let mut out = Vec::with_capacity(len);
            for id in chain {
                let block = sector(self.bytes, self.size, id)?;
                out.extend_from_slice(&block[..self.size.min(len - out.len())]);
            }
            Ok(out)
        }
    }
}
