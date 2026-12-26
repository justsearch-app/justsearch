//! Tagged properties and compressed RTF in Outlook compound messages (MS-OXMSG, MS-OXRTFCP).
use crate::{
    binary::{Fault, Result, u32le},
    cfb::{Compound, Storage},
};
use std::{borrow::Cow, collections::HashMap, time::Instant};

pub const PROPERTIES: usize = 100_000;
pub const STRING8: u16 = 0x001e;
pub const UNICODE: u16 = 0x001f;
pub const BINARY: u16 = 0x0102;
const PROPERTY_STREAM: &str = "__properties_version1.0";
const ATTACH_DATA_OBJECT: u32 = 0x3701000d;

pub enum Header {
    Message,
    Embedded,
    Attachment,
}

pub fn is_message(cfb: &Compound<'_>, root: Storage) -> bool {
    cfb.has_stream(root, PROPERTY_STREAM)
}

pub fn attachments(cfb: &Compound<'_>, root: Storage) -> Vec<(u32, Storage)> {
    let mut attachments: Vec<_> = cfb
        .storages(root)
        .filter_map(|name| {
            let id = name.strip_prefix("__ATTACH_VERSION1.0_#")?;
            if id.len() != 8 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            Some((u32::from_str_radix(id, 16).ok()?, cfb.storage(root, &name)?))
        })
        .collect();
    attachments.sort_unstable_by_key(|&(id, _)| id);
    attachments
}

/// One record's remaining expansion budget is shared with the outer container.
fn stream(
    cfb: &mut Compound<'_>,
    root: Storage,
    name: &str,
    remaining: u64,
) -> Result<Option<Vec<u8>>> {
    if cfb
        .stream_size(root, name)
        .is_some_and(|size| size > remaining)
    {
        return Err(Fault::Bound("expanded", 0));
    }
    cfb.with_storage(root, None, |cfb| cfb.open_stream(root, name))
}

pub struct Properties {
    root: Storage,
    values: HashMap<u32, u32>,
}

impl Properties {
    pub fn read(
        cfb: &mut Compound<'_>,
        root: Storage,
        header: Header,
        remaining: u64,
        charge: impl FnOnce(usize),
        warn: impl FnOnce(&str),
    ) -> Result<Self> {
        let header = match header {
            Header::Message => 32,
            Header::Embedded => 24,
            Header::Attachment => 8,
        };
        if cfb
            .stream_size(root, PROPERTY_STREAM)
            .is_some_and(|size| size.saturating_sub(header as u64) / 16 > PROPERTIES as u64)
        {
            return Err(Fault::Bound("properties", PROPERTIES));
        }
        let bytes = stream(cfb, root, PROPERTY_STREAM, remaining)?
            .ok_or_else(|| Fault::bad("missing MSG property stream"))?;
        charge(bytes.len());
        let entries = bytes
            .get(header..)
            .ok_or_else(|| Fault::bad("short MSG property header"))?;
        let (entries, tail) = entries.as_chunks::<16>();
        if !tail.is_empty() {
            warn("partial MSG property entry ignored");
        }
        let mut values = HashMap::new();
        for entry in entries {
            let tag = u32le(entry, 0)?;
            if (tag >> 16) < 0x8000
                && matches!(tag as u16, 3 | 11 | 13 | STRING8 | UNICODE | BINARY)
            {
                let value = u32le(entry, 8)?;
                values.entry(tag).or_insert(value);
            }
        }
        Ok(Self { root, values })
    }

    pub fn has(&self, id: u16, ty: u16) -> bool {
        self.values.contains_key(&tag(id, ty))
    }

    pub fn integer(&self, id: u16) -> Option<u32> {
        self.values.get(&tag(id, 3)).copied()
    }

    pub fn boolean(&self, id: u16) -> bool {
        self.values
            .get(&tag(id, 11))
            .is_some_and(|&v| v as u16 != 0)
    }

    pub fn attached_storage(&self, cfb: &Compound<'_>) -> Result<Storage> {
        if self.values.get(&ATTACH_DATA_OBJECT) != Some(&u32::MAX) {
            return Err(Fault::bad("missing MSG attached object property"));
        }
        cfb.storage(self.root, "__substg1.0_3701000D")
            .ok_or_else(|| Fault::bad("missing MSG attached object storage"))
    }

    pub fn bytes(
        &self,
        cfb: &mut Compound<'_>,
        id: u16,
        ty: u16,
        remaining: u64,
        charge: impl FnOnce(usize),
        mut warn: impl FnMut(&str),
    ) -> Result<Option<Vec<u8>>> {
        let tag = tag(id, ty);
        let Some(&declared) = self.values.get(&tag) else {
            return Ok(None);
        };
        let name = format!("__substg1.0_{tag:08X}");
        let mut bytes = stream(cfb, self.root, &name, remaining)?
            .ok_or_else(|| Fault::bad(format!("missing MSG stream {name}")))?;
        charge(bytes.len());
        let nul: &[u8] = match ty {
            STRING8 => &[0],
            UNICODE => &[0, 0],
            _ => &[],
        };
        if bytes.len().saturating_add(nul.len()) < declared as usize {
            warn(&format!(
                "MSG property {tag:08X} shorter than its declared size"
            ));
        }
        bytes.truncate(declared as usize);
        if ty == UNICODE && !bytes.len().is_multiple_of(2) {
            warn(&format!(
                "MSG property {tag:08X} has an incomplete UTF-16LE unit"
            ));
        } else if bytes.ends_with(nul) {
            bytes.truncate(bytes.len() - nul.len());
        }
        Ok(Some(bytes))
    }
}

fn tag(id: u16, ty: u16) -> u32 {
    (u32::from(id) << 16) | u32::from(ty)
}

// Initial dictionary from MS-OXRTFCP 2.1.2.1.
const DICTIONARY: &[u8] = b"{\\rtf1\\ansi\\mac\\deff0\\deftab720{\\fonttbl;}{\\f0\\fnil \\froman \\fswiss \\fmodern \\fscript \\fdecor MS Sans SerifSymbolArialTimes New RomanCourier{\\colortbl\\red0\\green0\\blue0\r\n\\par \\pard\\plain\\f0\\fs20\\b\\i\\u\\tab\\tx";

pub fn decompress_rtf<'a>(
    bytes: &'a [u8],
    remaining: u64,
    deadline: Instant,
    charge: impl FnOnce(usize),
    warn: impl FnOnce(&str),
) -> Result<Cow<'a, [u8]>> {
    let [size, raw, magic, crc] = bytes
        .get(..16)
        .and_then(|hdr| hdr.as_chunks::<4>().0.try_into().ok())
        .ok_or_else(|| Fault::bad("short compressed RTF header"))?;
    let raw = u32::from_le_bytes(raw) as usize;
    if u32::from_le_bytes(size) as usize != bytes.len() - 4 {
        return Err(Fault::bad("inconsistent compressed RTF size"));
    }
    let data = &bytes[16..];
    if &magic == b"MELA" {
        if raw != data.len() {
            return Err(Fault::bad("inconsistent uncompressed RTF size"));
        }
        if raw as u64 > remaining {
            return Err(Fault::Bound("expanded", 0));
        }
        charge(raw);
        if crc != [0; 4] {
            warn("uncompressed RTF CRC mismatch");
        }
        return Ok(Cow::Borrowed(data));
    }
    if &magic != b"LZFu" {
        return Err(Fault::bad("unknown compressed RTF type"));
    }
    // Eight 17-byte references need 17 input bytes. This also rejects impossible
    // raw sizes before allocating, regardless of the remaining expansion budget.
    if raw > data.len().saturating_mul(8) {
        return Err(Fault::bad("inconsistent compressed RTF raw size"));
    }
    let max = raw.min(remaining as usize);
    // An over-budget stream still needs its tokens checked for damage. Walk the
    // dictionary without retaining output that cannot be admitted as a body.
    let mut output = Vec::with_capacity(if max == raw { raw } else { 0 });
    let mut written = 0;
    let result = lzfu(data, &mut written, max, raw, deadline, |byte| {
        if max == raw {
            output.push(byte);
        }
    });
    charge(written);
    result?;
    let mut checksum = crc32fast::Hasher::new_with_initial(u32::MAX);
    checksum.update(data);
    if !checksum.finalize() != u32::from_le_bytes(crc) {
        warn("compressed RTF CRC mismatch");
    }
    Ok(Cow::Owned(output))
}

fn lzfu(
    data: &[u8],
    written: &mut usize,
    max: usize,
    raw: usize,
    deadline: Instant,
    mut emit: impl FnMut(u8),
) -> Result<()> {
    let mut dict = [b' '; 4096];
    dict[..DICTIONARY.len()].copy_from_slice(DICTIONARY);
    let mut write = DICTIONARY.len();
    let mut input = data.iter().copied();
    let mut clock_at = 0;
    while let Some(flags) = input.next() {
        if *written >= clock_at {
            if Instant::now() >= deadline {
                return Err(Fault::Time);
            }
            clock_at = written.saturating_add(65536);
        }
        for bit in 0..8 {
            let first = input
                .next()
                .ok_or_else(|| Fault::bad("missing compressed RTF end"))?;
            if flags & (1 << bit) == 0 {
                check_size(*written + 1, max, raw)?;
                dict[write] = first;
                write = (write + 1) & 4095;
                emit(first);
                *written += 1;
                continue;
            }
            let second = input
                .next()
                .ok_or_else(|| Fault::bad("short compressed RTF reference"))?;
            let offset = ((first as usize) << 4) | ((second as usize) >> 4);
            if offset == write {
                return if *written == raw {
                    Ok(())
                } else {
                    Err(Fault::bad("inconsistent compressed RTF raw size"))
                };
            }
            let len = (second as usize & 15) + 2;
            check_size(*written + len, max, raw)?;
            for i in 0..len {
                let byte = dict[(offset + i) & 4095];
                dict[write] = byte;
                write = (write + 1) & 4095;
                emit(byte);
            }
            *written += len;
        }
    }
    Err(Fault::bad("missing compressed RTF end"))
}

fn check_size(size: usize, max: usize, raw: usize) -> Result<()> {
    if size > raw {
        return Err(Fault::bad("inconsistent compressed RTF raw size"));
    }
    if size > max {
        return Err(Fault::Bound("expanded", 0));
    }
    Ok(())
}
