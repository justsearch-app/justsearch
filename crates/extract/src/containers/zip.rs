//! ZIP central-directory parsing and bounded entry inflation. No paths are opened or materialized.
use super::encoding;
use flate2::{Decompress, FlushDecompress, Status};
use std::time::Instant;
fn u16le(b: &[u8], i: usize) -> Result<u16, String> {
    let s = b.get(i..i + 2).ok_or("damaged ZIP directory")?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32le(b: &[u8], i: usize) -> Result<u32, String> {
    let s = b.get(i..i + 4).ok_or("damaged ZIP directory")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
pub struct Entry<'a> {
    pub name: String,
    pub directory: bool,
    pub size: u64,
    packed: usize,
    flags: u16,
    method: u16,
    crc: u32,
    offset: usize,
    archive: &'a [u8],
}
pub struct Directory<'a> {
    pub entries: Vec<Entry<'a>>,
    pub cut: bool,
}
pub fn directory(bytes: &[u8], max: usize) -> Result<Directory<'_>, String> {
    let first = bytes.len().saturating_sub(65557);
    let end = (first..bytes.len().saturating_sub(21))
        .rev()
        .find(|&i| {
            bytes.get(i..i + 4) == Some(b"PK\x05\x06")
                && u16le(bytes, i + 20).is_ok_and(|n| i + 22 + usize::from(n) == bytes.len())
        })
        .ok_or("damaged ZIP end record")?;
    if u16le(bytes, end + 4)? != 0
        || u16le(bytes, end + 6)? != 0
        || u16le(bytes, end + 8)? != u16le(bytes, end + 10)?
    {
        return Err("split ZIP not supported".into());
    }
    let count = usize::from(u16le(bytes, end + 10)?);
    // Count is checked before allocating or walking the central directory.
    let cut = count > max;
    let offset = u32le(bytes, end + 16)? as usize;
    let size = u32le(bytes, end + 12)? as usize;
    let cd_end = offset
        .checked_add(size)
        .filter(|&n| n <= end)
        .ok_or("damaged ZIP directory size")?;
    let mut pos = offset;
    let mut entries = Vec::new();
    for _ in 0..count.min(max) {
        if cut && pos == cd_end {
            break;
        }
        let h = bytes
            .get(pos..pos.saturating_add(46))
            .filter(|s| s.starts_with(b"PK\x01\x02"))
            .ok_or("damaged ZIP central directory")?;
        let flags = u16le(h, 8)?;
        let name_len = usize::from(u16le(h, 28)?);
        let extra = usize::from(u16le(h, 30)?);
        let comment = usize::from(u16le(h, 32)?);
        let next = pos
            .checked_add(46 + name_len + extra + comment)
            .filter(|&n| n <= cd_end)
            .ok_or("damaged ZIP central entry")?;
        let name_bytes = &bytes[pos + 46..pos + 46 + name_len];
        let name = if flags & 0x800 != 0 {
            String::from_utf8_lossy(name_bytes).into_owned()
        } else {
            encoding::page(name_bytes, 437)
        };
        if u16le(h, 34)? != 0 {
            return Err("split ZIP entry not supported".into());
        }
        entries.push(Entry {
            name,
            directory: name_bytes.ends_with(b"/"),
            size: u64::from(u32le(h, 24)?),
            packed: u32le(h, 20)? as usize,
            flags,
            method: u16le(h, 10)?,
            crc: u32le(h, 16)?,
            offset: u32le(h, 42)? as usize,
            archive: bytes,
        });
        pos = next;
    }
    if !cut && pos != cd_end {
        return Err("damaged ZIP directory entry count".into());
    }
    Ok(Directory { entries, cut })
}
pub enum Unpack {
    Bytes(Vec<u8>),
    Damaged(String),
    Expanded,
}
impl Entry<'_> {
    pub fn locked(&self) -> bool {
        self.flags & 1 != 0 || self.method == 99
    }
    pub fn readable(&self) -> Result<(), String> {
        if self.locked() {
            return Err("encrypted ZIP entry".into());
        }
        if !matches!(self.method, 0 | 8) {
            return Err(format!(
                "unsupported ZIP compression method {}",
                self.method
            ));
        }
        Ok(())
    }
    pub fn unpack(&self, expanded: u64, deadline: Instant) -> Result<(Unpack, u64), String> {
        let bad = |s: &str| Ok((Unpack::Damaged(s.into()), 0));
        let h = match self
            .archive
            .get(self.offset..self.offset.saturating_add(30))
        {
            Some(h) if h.starts_with(b"PK\x03\x04") => h,
            _ => return bad("damaged ZIP local header"),
        };
        let start = self
            .offset
            .checked_add(30 + usize::from(u16le(h, 26)?) + usize::from(u16le(h, 28)?))
            .ok_or("damaged ZIP entry offset")?;
        // The packed size is central metadata; never trust the local header's name or sizes.
        let cd = self.packed;
        let Some(input) = self.archive.get(start..start.saturating_add(cd)) else {
            return bad("damaged ZIP compressed data");
        };
        let cap = self.size.min(expanded);
        let mut output = Vec::new();
        let mut crc = crc32fast::Hasher::new();
        let mut used = 0;
        let mut decoder = Decompress::new(false);
        let mut block = [0u8; 65536];
        loop {
            if Instant::now() >= deadline {
                return Err("time limit reached".into());
            }
            let room = (cap.saturating_sub(output.len() as u64).saturating_add(1))
                .min(block.len() as u64) as usize;
            let (n, done) = if self.method == 0 {
                let n = room.min(input.len().saturating_sub(used));
                block[..n].copy_from_slice(&input[used..used + n]);
                used += n;
                (n, used == input.len())
            } else {
                let old_in = decoder.total_in();
                let old_out = decoder.total_out();
                let result =
                    decoder.decompress(&input[used..], &mut block[..room], FlushDecompress::None);
                used += (decoder.total_in() - old_in) as usize;
                let n = (decoder.total_out() - old_out) as usize;
                let status = match result {
                    Ok(s) => s,
                    Err(_) => {
                        return Ok((
                            Unpack::Damaged("damaged deflate stream".into()),
                            output.len() as u64 + n as u64,
                        ));
                    }
                };
                if n == 0 && decoder.total_in() == old_in && status != Status::StreamEnd {
                    return Ok((
                        Unpack::Damaged("incomplete deflate stream".into()),
                        output.len() as u64,
                    ));
                }
                (n, status == Status::StreamEnd)
            };
            let produced = output.len() as u64 + n as u64;
            if produced > cap {
                return Ok((
                    if expanded < self.size {
                        Unpack::Expanded
                    } else {
                        Unpack::Damaged("ZIP output exceeds declared size".into())
                    },
                    produced.min(expanded),
                ));
            }
            output.extend_from_slice(&block[..n]);
            crc.update(&block[..n]);
            if done {
                let good =
                    produced == self.size && used == input.len() && crc.finalize() == self.crc;
                return Ok((
                    if good {
                        Unpack::Bytes(output)
                    } else {
                        Unpack::Damaged("ZIP size or CRC mismatch".into())
                    },
                    produced,
                ));
            }
        }
    }
}
