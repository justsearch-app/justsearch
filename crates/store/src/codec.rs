use crate::{Error, Kind, Result};
use jsr_record::checksum;

pub(crate) fn seal(mut b: Vec<u8>) -> Vec<u8> {
    b.extend_from_slice(&checksum(&b));
    b
}
pub(crate) fn checked(b: &[u8], verify: bool) -> Result<&[u8]> {
    if b.len() < 32 {
        return Err(Error::damage("missing checksum"));
    }
    let end = b.len() - 32;
    if verify && checksum(&b[..end]) != b[end..] {
        return Err(Error::damage("checksum mismatch"));
    }
    Ok(&b[..end])
}
pub(crate) fn sized(out: &mut Vec<u8>, b: &[u8]) -> Result<()> {
    out.extend_from_slice(
        &u32::try_from(b.len())
            .map_err(|_| Error::usage("field too large"))?
            .to_le_bytes(),
    );
    out.extend_from_slice(b);
    Ok(())
}
pub(crate) struct Cursor<'a> {
    pub bytes: &'a [u8],
    pub pos: usize,
    pub bound: usize,
}
impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8], bound: usize) -> Self {
        Self {
            bytes,
            pos: 0,
            bound,
        }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| Error::damage("length overflow"))?;
        let b = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| Error::damage("field exceeds file"))?;
        self.pos = end;
        Ok(b)
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| Error::damage("u32"))?,
        ))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| Error::damage("u64"))?,
        ))
    }
    pub fn sized(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()? as usize;
        if n > self.bound {
            return Err(Error::damage("field exceeds bound"));
        }
        self.take(n)
    }
    pub fn string(&mut self) -> Result<String> {
        String::from_utf8(self.sized()?.to_vec()).map_err(|_| Error::damage("non UTF-8 name"))
    }
    pub fn done(&self) -> Result<()> {
        if self.pos == self.bytes.len() {
            Ok(())
        } else {
            Err(Error::damage("trailing bytes"))
        }
    }
    pub fn form(&mut self, magic: &[u8], form: u32) -> Result<()> {
        if self.take(magic.len())? != magic {
            return Err(Error::damage("file header"));
        }
        let found = self.u32()?;
        if found != form {
            return Err(Error {
                newer_form: found > form && !crate::Plant::open().is("newer-store-form-as-old"),
                ..Error::new(Kind::AnotherForm, "another form")
            });
        }
        Ok(())
    }
}
pub(crate) fn header(magic: &[u8], form: u32) -> Vec<u8> {
    let mut b = magic.to_vec();
    b.extend_from_slice(&form.to_le_bytes());
    b
}
