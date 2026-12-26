use crate::{Error, failed};

/// Only IFD0's inline SHORT orientation is needed. Never follows sub-IFDs or next pointers.
pub(crate) fn orientation(bytes: &[u8]) -> Result<u16, Error> {
    let invalid = || failed("invalid EXIF orientation directory");
    let little = match bytes.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(invalid()),
    };
    let short = |at: usize| -> Result<u16, Error> {
        let b: [u8; 2] = bytes
            .get(at..at.checked_add(2).ok_or_else(invalid)?)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?;
        Ok(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let long = |at: usize| -> Result<u32, Error> {
        let b: [u8; 4] = bytes
            .get(at..at.checked_add(4).ok_or_else(invalid)?)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?;
        Ok(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    if short(2)? != 42 {
        return Err(invalid());
    }
    let start = usize::try_from(long(4)?).map_err(|_| invalid())?;
    let count = usize::from(short(start)?);
    let entries = start.checked_add(2).ok_or_else(invalid)?;
    let end = entries.checked_add(count * 12).ok_or_else(invalid)?;
    if end > bytes.len() {
        return Err(invalid());
    }
    for at in (entries..end).step_by(12) {
        if short(at)? == 274 {
            if short(at + 2)? != 3 || long(at + 4)? != 1 {
                return Err(invalid());
            }
            let value = short(at + 8)?;
            return if (1..=8).contains(&value) {
                Ok(value)
            } else {
                Err(invalid())
            };
        }
    }
    Ok(1)
}

/// One EXIF block, read by its directories. Every step stays inside the
/// block; what does not fit is absent.
pub(crate) struct Block<'a> {
    bytes: &'a [u8],
    little: bool,
}

pub(crate) struct Field {
    pub(crate) tag: u16,
    pub(crate) kind: u16,
    count: usize,
    // Where the value, or the offset to it, stands.
    at: usize,
}

impl<'a> Block<'a> {
    pub(crate) fn open(bytes: &'a [u8]) -> Option<Self> {
        let little = match bytes.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let block = Self { bytes, little };
        (block.short(2)? == 42).then_some(block)
    }

    fn short(&self, at: usize) -> Option<u16> {
        let b: [u8; 2] = self.bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    fn long(&self, at: usize) -> Option<u32> {
        let b: [u8; 4] = self.bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    pub(crate) fn first(&self) -> Option<impl Iterator<Item = Field> + '_> {
        self.directory(self.long(4)?)
    }

    /// The fields of the directory at `start`: at most 65,535 of 12 bytes.
    pub(crate) fn directory(&self, start: u32) -> Option<impl Iterator<Item = Field> + '_> {
        let start = usize::try_from(start).ok()?;
        let count = usize::from(self.short(start)?);
        Some((0..count).map_while(move |n| {
            let at = start.checked_add(2 + n * 12)?;
            Some(Field {
                tag: self.short(at)?,
                kind: self.short(at + 2)?,
                count: usize::try_from(self.long(at + 4)?).ok()?,
                at: at + 8,
            })
        }))
    }

    pub(crate) fn long_of(&self, field: &Field) -> Option<u32> {
        (field.count == 1).then(|| self.long(field.at)).flatten()
    }

    /// A short text: a date, a direction.
    pub(crate) fn words_of(&self, field: &Field) -> Option<&'a [u8]> {
        if field.kind != 2 || field.count > 64 {
            return None;
        }
        let at = if field.count <= 4 {
            field.at
        } else {
            usize::try_from(self.long(field.at)?).ok()?
        };
        self.bytes.get(at..at.checked_add(field.count)?)
    }

    /// Three fractions: degrees, minutes and seconds.
    pub(crate) fn three_of(&self, field: &Field) -> Option<[f64; 3]> {
        if field.kind != 5 || field.count != 3 {
            return None;
        }
        let from = usize::try_from(self.long(field.at)?).ok()?;
        let mut out = [0.0; 3];
        for (n, part) in out.iter_mut().enumerate() {
            let at = from.checked_add(n * 8)?;
            let (over, under) = (self.long(at)?, self.long(at.checked_add(4)?)?);
            if under == 0 {
                // Cameras without seconds write 0/0 there.
                if over != 0 || n == 0 {
                    return None;
                }
                continue;
            }
            *part = f64::from(over) / f64::from(under);
        }
        Some(out)
    }
}
