use crate::{
    Error, Options, Result,
    codec::{self, Cursor},
    disk::Disk,
};
const HEADER: usize = 56;
const MAGIC: &[u8] = b"JSPIE001";
pub(crate) fn header(length: u64, block_bytes: usize) -> Vec<u8> {
    let mut h = codec::header(MAGIC, 1);
    h.extend_from_slice(&length.to_le_bytes());
    h.extend_from_slice(&(block_bytes as u32).to_le_bytes());
    codec::seal(h)
}
pub(crate) fn read(
    disk: &dyn Disk,
    name: &str,
    file_len: u64,
    offset: u64,
    len: usize,
    o: &Options,
    verify: bool,
) -> Result<Vec<u8>> {
    if disk.length(name)? != file_len || file_len < HEADER as u64 || file_len > o.max_file_bytes {
        return Err(Error::damage("piece length"));
    }
    let h = disk.read(name, 0, HEADER)?;
    let mut c = Cursor::new(codec::checked(&h, verify)?, o.max_item_bytes);
    c.form(MAGIC, 1)?;
    let size = c.u64()?;
    let block = c.u32()? as u64;
    c.done()?;
    let file_bound = o.max_file_bytes;
    #[cfg(feature = "planted")]
    let file_bound = if crate::Plant::open().is("sum-unchecked") {
        u64::MAX
    } else {
        file_bound
    };
    if block == 0 || block > o.max_item_bytes as u64 || size > file_bound {
        return Err(Error::damage("piece header lengths"));
    }
    let physical = size
        .div_ceil(block)
        .checked_mul(32)
        .and_then(|n| n.checked_add(size))
        .and_then(|n| n.checked_add(HEADER as u64));
    #[cfg(feature = "planted")]
    let physical = if crate::Plant::open().is("sum-unchecked") {
        Some(
            (HEADER as u64)
                .wrapping_add(size)
                .wrapping_add(size.div_ceil(block).wrapping_mul(32)),
        )
    } else {
        physical
    };
    if physical != Some(file_len) {
        return Err(Error::damage("piece header lengths"));
    }
    if offset > size || len as u64 > size - offset || len > o.max_item_bytes {
        return Err(Error::usage("piece read exceeds length or bound"));
    }
    // The range comparison above proves this addition stays within size.
    let end = offset + len as u64;
    let mut out = Vec::with_capacity(len);
    if len == 0 {
        return Ok(out);
    }
    for i in offset / block..=(end - 1) / block {
        // i <= (end - 1) / block and end <= size, so start <= size.
        let start = i * block;
        let content = (size - start).min(block);
        let physical_start = block
            .checked_add(32)
            .and_then(|n| i.checked_mul(n))
            .and_then(|n| n.checked_add(HEADER as u64))
            .ok_or_else(|| Error::damage("piece block offset overflow"))?;
        let physical_len = content
            .checked_add(32)
            .ok_or_else(|| Error::damage("piece block length overflow"))?;
        let physical_end = physical_start
            .checked_add(physical_len)
            .ok_or_else(|| Error::damage("piece block end overflow"))?;
        if physical_end > file_len {
            return Err(Error::damage("piece block exceeds file"));
        }
        let b = disk.read(name, physical_start, physical_len as usize)?;
        let b = codec::checked(&b, verify)?;
        let lo = offset.saturating_sub(start) as usize;
        let hi = (end - start).min(content) as usize;
        out.extend_from_slice(&b[lo..hi]);
    }
    Ok(out)
}
