//! Recognize Office encryption streams in a bounded CFB directory (MS-CFB).
//! Stream contents are neither opened nor decrypted.
use crate::Limits;
use std::collections::HashSet;

const END: u32 = 0xfffffffe;
const FREE: u32 = 0xffffffff;

fn word(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}
fn dword(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
fn name(entry: &[u8]) -> Option<String> {
    let length = usize::from(word(entry, 64)?);
    if !(2..=64).contains(&length) || length % 2 != 0 || word(entry, length - 2)? != 0 {
        return None;
    }
    let units: Vec<_> = entry
        .get(..length - 2)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    String::from_utf16(&units).ok()
}

pub(crate) fn encrypted(bytes: &[u8], limits: &Limits) -> bool {
    encryption_streams(bytes, limits).unwrap_or(false)
}
fn encryption_streams(bytes: &[u8], limits: &Limits) -> Option<bool> {
    if bytes.len() < 512
        || bytes.len() as u64 > limits.max_input_bytes
        || bytes.get(..8)? != [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]
        || word(bytes, 28)? != 0xfffe
        || word(bytes, 32)? != 6
        || dword(bytes, 56)? != 4096
    {
        return None;
    }
    let version = word(bytes, 26)?;
    let size = match (version, word(bytes, 30)?) {
        (3, 9) => 512,
        (4, 12) => 4096,
        _ => return None,
    };
    if !bytes.len().is_multiple_of(size) || (version == 3 && dword(bytes, 40)? != 0) {
        return None;
    }
    let sectors = bytes.len().checked_div(size)?.checked_sub(1)?;
    let sector = |id: u32| -> Option<&[u8]> {
        let start = usize::try_from(id)
            .ok()?
            .checked_add(1)?
            .checked_mul(size)?;
        bytes.get(start..start.checked_add(size)?)
    };
    let fat_count = usize::try_from(dword(bytes, 44)?).ok()?;
    let difat_count = usize::try_from(dword(bytes, 72)?).ok()?;
    if fat_count == 0 || fat_count > sectors || difat_count > sectors {
        return None;
    }
    let mut fat = Vec::new();
    let mut used = HashSet::new();
    let mut add_fat = |id| -> Option<()> {
        sector(id)?;
        if fat.len() >= fat_count || !used.insert(id) {
            return None;
        }
        fat.push(id);
        Some(())
    };
    for offset in (76..512).step_by(4) {
        let id = dword(bytes, offset)?;
        if id != FREE {
            add_fat(id)?;
        }
    }
    let mut difat_id = dword(bytes, 68)?;
    let mut difat = HashSet::new();
    for _ in 0..difat_count {
        if !difat.insert(difat_id) {
            return None;
        }
        let table = sector(difat_id)?;
        for offset in (0..size - 4).step_by(4) {
            let id = dword(table, offset)?;
            if id != FREE {
                add_fat(id)?;
            }
        }
        difat_id = dword(table, size - 4)?;
    }
    if fat.len() != fat_count || difat_id != END || !difat.is_disjoint(&used) {
        return None;
    }
    let next = |id: u32| -> Option<u32> {
        let id = usize::try_from(id).ok()?;
        dword(sector(*fat.get(id / (size / 4))?)?, (id % (size / 4)) * 4)
    };
    for &id in &fat {
        if next(id)? != 0xfffffffd {
            return None;
        }
    }
    for &id in &difat {
        if next(id)? != 0xfffffffc {
            return None;
        }
    }
    used.extend(difat);
    let mut entries = Vec::new();
    let mut id = dword(bytes, 48)?;
    let mut directory_sectors = 0u64;
    while id != END {
        if !used.insert(id) {
            return None;
        }
        directory_sectors += 1;
        if directory_sectors * size as u64 > limits.max_part_bytes.min(limits.max_total_bytes) {
            return None;
        }
        let table = sector(id)?;
        for entry in table.as_chunks::<128>().0 {
            if entries.len() >= limits.max_entries {
                return None;
            }
            entries.push(entry.as_slice());
        }
        id = next(id)?;
    }
    if version == 4 && directory_sectors != u64::from(dword(bytes, 40)?) {
        return None;
    }
    let root = *entries.first()?;
    if root[66] != 5
        || name(root)? != "Root Entry"
        || dword(root, 68)? != FREE
        || dword(root, 72)? != FREE
    {
        return None;
    }
    let mut pending = vec![dword(root, 76)?];
    let mut visited = HashSet::new();
    let (mut info, mut package) = (false, false);
    while let Some(id) = pending.pop() {
        if id == FREE {
            continue;
        }
        if !visited.insert(id) {
            return None;
        }
        let entry = *entries.get(usize::try_from(id).ok()?)?;
        let label = name(entry)?;
        match entry[66] {
            1 => {} // Storage: its children are not root encryption streams.
            2 if dword(entry, 76)? == FREE => {
                info |= label == "EncryptionInfo";
                package |= label == "EncryptedPackage";
            }
            _ => return None,
        }
        pending.push(dword(entry, 68)?);
        pending.push(dword(entry, 72)?);
    }
    Some(info && package)
}
