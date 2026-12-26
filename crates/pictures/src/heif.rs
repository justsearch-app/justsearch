//! What a HEIF container says about its photo, read without decoding a pixel: the stored
//! EXIF block and the primary picture's size and turn. Only the boxes on that way are
//! looked at. Every offset and length in them is the file's own claim, so each is checked
//! against the box that holds it, and every walk is over bytes that are there.
use crate::{Error, failed};

/// The EXIF block of a phone photo is a few KiB. This leaves room for maker notes.
const MAX_EXIF: usize = 1 << 20;
/// An item may lie in pieces. A camera writes one, so this is a guess well above.
const MAX_EXTENTS: usize = 64;
/// EXIF blocks looked at for the one of the primary picture, as each look reads all links.
const MAX_EXIF_ITEMS: usize = 16;

fn broken() -> Error {
    failed("invalid HEIF container")
}

/// Whether the bytes begin as a HEIF still picture. Other files of the same
/// container family, such as videos, name other brands.
pub fn is_heif(bytes: &[u8]) -> bool {
    let brands = |body: &[u8]| {
        let (all, _) = body.as_chunks::<4>();
        // The second word is the major brand's version, not a brand.
        all.iter()
            .enumerate()
            .any(|(at, brand)| at != 1 && STILL.contains(&brand))
    };
    matches!(Boxes(bytes).next(), Some(Ok((b"ftyp", body))) if brands(body))
}
const STILL: [&[u8; 4]; 7] = [
    b"heic", b"heix", b"heim", b"heis", b"mif1", b"mif2", b"miaf",
];

/// The TIFF-structured EXIF block stored for the primary picture, if there is one.
/// A block that names no picture counts too: some writers leave the link out.
pub(crate) fn exif(bytes: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let Some(meta) = Meta::read(bytes)? else {
        return Ok(None);
    };
    let mut linked = None;
    let mut unlinked = None;
    let mut looked = 0;
    for item in Items::new(meta.need(b"iinf")?)? {
        let (id, kind) = item?;
        if kind != *b"Exif" {
            continue;
        }
        looked += 1;
        if looked > MAX_EXIF_ITEMS {
            break;
        }
        match meta.described(id)? {
            Some(true) => {
                linked = Some(id);
                break;
            }
            Some(false) => {}
            None => {
                unlinked.get_or_insert(id);
            }
        }
    }
    let Some(id) = linked.or(unlinked) else {
        return Ok(None);
    };
    let stored = meta.item(bytes, id)?;
    // The item begins with the distance from its fifth byte to the TIFF header.
    let mut at = Reader(&stored);
    let skip = at.number(4)?;
    let skip = usize::try_from(skip).map_err(|_| broken())?;
    let tiff = at.0.get(skip..).ok_or_else(broken)?;
    // Some writers count from the wrong place and leave the marker in front.
    let tiff = tiff.strip_prefix(b"Exif\0\0").unwrap_or(tiff);
    if !(tiff.starts_with(b"II*\0") || tiff.starts_with(b"MM\0*")) {
        return Err(failed("invalid EXIF block in the HEIF container"));
    }
    Ok(Some(tiff.to_vec()))
}

/// Width and height of the primary picture as it is meant to be seen, upright.
/// A crop the file asks for is not taken off: this only sizes the picture.
pub(crate) fn dimensions(bytes: &[u8]) -> Result<(u32, u32), Error> {
    let meta = Meta::read(bytes)?.ok_or_else(broken)?;
    let id = meta.primary()?;
    let iprp = meta.need(b"iprp")?;
    let store = find(iprp, b"ipco")?.ok_or_else(broken)?;
    let mut size = None;
    let mut turned = false;
    for index in properties(iprp, id)? {
        // Indexes count from one, and zero says "none".
        let Some(at) = index.checked_sub(1) else {
            continue;
        };
        match Boxes(store).nth(at).ok_or_else(broken)?? {
            (b"ispe", body) => {
                let mut body = Reader(body);
                body.number(4)?;
                size = Some((body.number(4)? as u32, body.number(4)? as u32));
            }
            (b"irot", body) => turned ^= Reader(body).number(1)? & 1 == 1,
            _ => {}
        }
    }
    match size {
        Some((w, h)) if w > 0 && h > 0 => Ok(if turned { (h, w) } else { (w, h) }),
        _ => Err(failed("missing HEIF dimensions")),
    }
}

/// Whether picture data the container speaks of lies beyond the file's end: a copy cut short.
/// Such a photo still shows the part that is there.
pub fn incomplete(bytes: &[u8]) -> bool {
    let beyond = || -> Result<bool, Error> {
        let Some(meta) = Meta::read(bytes)? else {
            return Ok(false);
        };
        let mut beyond = false;
        meta.places(|item| {
            beyond |= !item.inside
                && item.pieces()?.any(|(at, length)| {
                    at.checked_add(length)
                        .is_none_or(|end| end > bytes.len() as u64)
                });
            Ok(false)
        })?;
        Ok(beyond)
    };
    beyond().unwrap_or(false)
}

/// Big-endian numbers off the front of a slice.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let (head, rest) = self.0.split_at_checked(count).ok_or_else(broken)?;
        self.0 = rest;
        Ok(head)
    }
    /// Zero to eight bytes. No bytes make a zero, as the container's own tables use it.
    fn number(&mut self, count: usize) -> Result<u64, Error> {
        Ok(self
            .take(count)?
            .iter()
            .fold(0, |sum, &byte| sum << 8 | u64::from(byte)))
    }
}

/// The boxes lying side by side in a slice: type and body.
struct Boxes<'a>(&'a [u8]);

impl<'a> Iterator for Boxes<'a> {
    type Item = Result<(&'a [u8; 4], &'a [u8]), Error>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let one = |all: &'a [u8]| {
            let mut at = Reader(all);
            let size = at.number(4)?;
            let kind = at.take(4)?.first_chunk().ok_or_else(broken)?;
            let size = match size {
                0 => all.len(),
                1 => usize::try_from(at.number(8)?).map_err(|_| broken())?,
                n => n as usize,
            };
            let head = all.len() - at.0.len();
            let body = all.get(head..size).ok_or_else(broken)?;
            Ok(((kind, body), &all[size..]))
        };
        match one(self.0) {
            Ok((found, rest)) => {
                self.0 = rest;
                Some(Ok(found))
            }
            Err(why) => {
                self.0 = &[];
                Some(Err(why))
            }
        }
    }
}

fn find<'a>(boxes: &'a [u8], kind: &[u8; 4]) -> Result<Option<&'a [u8]>, Error> {
    for found in Boxes(boxes) {
        let (name, body) = found?;
        if name == kind {
            return Ok(Some(body));
        }
    }
    Ok(None)
}

/// The boxes of the file's one `meta` box.
struct Meta<'a>(&'a [u8]);

impl<'a> Meta<'a> {
    /// A cut file can end inside its picture data, after a whole `meta` box.
    fn read(bytes: &'a [u8]) -> Result<Option<Self>, Error> {
        if !is_heif(bytes) {
            return Err(failed("not a HEIF picture"));
        }
        Ok(match find(bytes, b"meta")? {
            Some(body) => Some(Self(body.get(4..).ok_or_else(broken)?)),
            None => None,
        })
    }
    fn need(&self, kind: &[u8; 4]) -> Result<&'a [u8], Error> {
        find(self.0, kind)?.ok_or_else(broken)
    }
    fn primary(&self) -> Result<u32, Error> {
        let mut at = Reader(self.need(b"pitm")?);
        let wide = at.number(4)? >> 24 != 0;
        Ok(at.number(if wide { 4 } else { 2 })? as u32)
    }
    /// Whether the item describes the primary picture; none when it names no picture.
    fn described(&self, item: u32) -> Result<Option<bool>, Error> {
        let Some(links) = find(self.0, b"iref")? else {
            return Ok(None);
        };
        let primary = self.primary()?;
        let mut links = Reader(links);
        let id = if links.number(4)? >> 24 == 0 { 2 } else { 4 };
        let mut any = None;
        for link in Boxes(links.0) {
            let (b"cdsc", body) = link? else { continue };
            let mut body = Reader(body);
            if body.number(id)? as u32 != item {
                continue;
            }
            for _ in 0..body.number(2)? {
                let found = body.number(id)? as u32 == primary;
                any = Some(any.unwrap_or(false) || found);
            }
        }
        Ok(any)
    }
    /// Where each item lies, until `seen` says it has seen enough.
    fn places(&self, mut seen: impl FnMut(Stored<'a>) -> Result<bool, Error>) -> Result<(), Error> {
        let mut at = Reader(self.need(b"iloc")?);
        let version = at.number(4)? >> 24;
        if version > 2 {
            return Err(broken());
        }
        let sizes = at.number(2)?;
        let size = |shift: u32| match sizes >> shift & 15 {
            n @ (0 | 4 | 8) => Ok(n as usize),
            _ => Err(broken()),
        };
        let (offset, length, base) = (size(12)?, size(8)?, size(4)?);
        let index = if version == 0 { 0 } else { size(0)? };
        let id = if version == 2 { 4 } else { 2 };
        for _ in 0..at.number(id)? {
            let item = at.number(id)? as u32;
            let place = if version == 0 { 0 } else { at.number(2)? & 15 };
            let other_file = at.number(2)? != 0;
            let start = at.number(base)?;
            let count = at.number(2)? as usize;
            let row = [index, offset, length];
            let width = row.iter().sum::<usize>();
            // Rows without a byte cost a file nothing, however many it claims.
            let count = if width == 0 { count.min(1) } else { count };
            let table = at.take(count * width)?;
            let known = !other_file && place < 2;
            let stored = Stored {
                item,
                known,
                inside: place == 1,
                start,
                row,
                count,
                table,
            };
            if seen(stored)? {
                break;
            }
        }
        Ok(())
    }
    /// One item's stored bytes, put together from its pieces.
    fn item(&self, file: &[u8], wanted: u32) -> Result<Vec<u8>, Error> {
        let mut found = None;
        self.places(|stored| {
            if stored.item == wanted {
                found = Some(stored);
            }
            Ok(found.is_some())
        })?;
        let found = found.ok_or_else(broken)?;
        // Data built from other items, or kept in another file, is never followed.
        if !found.known {
            return Err(failed("HEIF item is stored in an unsupported way"));
        }
        if found.count > MAX_EXTENTS {
            return Err(broken());
        }
        let from = if found.inside {
            self.need(b"idat")?
        } else {
            file
        };
        let mut stored = Vec::new();
        for (first, length) in found.pieces()? {
            let first = usize::try_from(first).map_err(|_| broken())?;
            let rest = from.get(first..).ok_or_else(broken)?;
            // No length means the rest of the place.
            let length = match usize::try_from(length).map_err(|_| broken())? {
                0 => rest.len(),
                n => n,
            };
            let piece = rest.get(..length).ok_or_else(broken)?;
            if stored.len() + piece.len() > MAX_EXIF {
                return Err(failed("EXIF block of the HEIF container is too large"));
            }
            stored.extend_from_slice(piece);
        }
        Ok(stored)
    }
}

/// Where one item lies: its row in the `iloc` box.
struct Stored<'a> {
    item: u32,
    /// In this file or its `idat` box.
    known: bool,
    inside: bool,
    start: u64,
    row: [usize; 3],
    count: usize,
    table: &'a [u8],
}
impl Stored<'_> {
    /// Start and length of each piece.
    fn pieces(&self) -> Result<impl Iterator<Item = (u64, u64)>, Error> {
        let mut at = Reader(self.table);
        let mut pieces = Vec::new();
        for _ in 0..self.count {
            at.take(self.row[0])?;
            let offset = at.number(self.row[1])?;
            let first = self.start.checked_add(offset).ok_or_else(broken)?;
            pieces.push((first, at.number(self.row[2])?));
        }
        Ok(pieces.into_iter())
    }
}

/// Number and type of each item in an `iinf` box.
struct Items<'a>(Boxes<'a>);

impl<'a> Items<'a> {
    fn new(body: &'a [u8]) -> Result<Self, Error> {
        let mut at = Reader(body);
        let wide = at.number(4)? >> 24 != 0;
        at.number(if wide { 4 } else { 2 })?;
        Ok(Self(Boxes(at.0)))
    }
}

impl Iterator for Items<'_> {
    type Item = Result<(u32, [u8; 4]), Error>;
    fn next(&mut self) -> Option<Self::Item> {
        let one = |body| {
            let mut at = Reader(body);
            let id = match at.number(4)? >> 24 {
                2 => 2,
                3 => 4,
                // Older entries have a MIME type instead, which no EXIF block uses.
                _ => return Ok((0, [0; 4])),
            };
            let id = at.number(id)? as u32;
            at.number(2)?;
            let kind = at.take(4)?.first_chunk().ok_or_else(broken)?;
            Ok((id, *kind))
        };
        Some(self.0.next()?.and_then(|(_, body)| one(body)))
    }
}

/// The one-based places in `ipco` of an item's properties, in the order they apply.
fn properties(iprp: &[u8], wanted: u32) -> Result<Vec<usize>, Error> {
    for found in Boxes(iprp) {
        let (b"ipma", body) = found? else { continue };
        let mut at = Reader(body);
        let head = at.number(4)?;
        let id = if head >> 24 == 0 { 2 } else { 4 };
        let wide = head & 1 == 1;
        for _ in 0..at.number(4)? {
            let found = at.number(id)? as u32 == wanted;
            let count = at.number(1)? as usize;
            let mut entries = Reader(at.take(count * if wide { 2 } else { 1 })?);
            if found {
                // The top bit says that a reader must know the property.
                return (0..count)
                    .map(|_| {
                        Ok(if wide {
                            entries.number(2)? & 0x7fff
                        } else {
                            entries.number(1)? & 0x7f
                        } as usize)
                    })
                    .collect();
            }
        }
    }
    Err(failed("missing HEIF dimensions"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const TIFF: &[u8] = b"II*\0\x08\0\0\0\0\0\0\0\0\0";

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = (body.len() as u32 + 8).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    /// A photo's container as phones write it: item 1 is the picture (400 by 300, turned
    /// a quarter), item 2 its EXIF block, stored in `pieces`. No pixels.
    pub(crate) fn photo(pieces: &[&[u8]], linked_to: Option<u16>) -> Vec<u8> {
        let infe = |id: u8, kind: &[u8; 4]| {
            boxed(
                b"infe",
                &[&[2, 0, 0, 0, 0, id, 0, 0], &kind[..], &[0]].concat(),
            )
        };
        let iinf = [
            &[0, 0, 0, 0, 0, 2][..],
            &infe(1, b"hvc1"),
            &infe(2, b"Exif"),
        ]
        .concat();
        let size = [&[0; 4][..], &400u32.to_be_bytes(), &300u32.to_be_bytes()].concat();
        let ipco = [boxed(b"ispe", &size), boxed(b"irot", &[3])].concat();
        let ipma = [0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 2, 0x81, 0x82];
        let iprp = [boxed(b"ipco", &ipco), boxed(b"ipma", &ipma)].concat();
        let mut iloc = vec![1, 0, 0, 0, 0x44, 0, 0, 1, 0, 2, 0, 1, 0, 0];
        iloc.extend_from_slice(&(pieces.len() as u16).to_be_bytes());
        let mut at = 0u32;
        for piece in pieces {
            iloc.extend_from_slice(&at.to_be_bytes());
            iloc.extend_from_slice(&(piece.len() as u32).to_be_bytes());
            at += piece.len() as u32;
        }
        let mut meta = [
            &[0; 4][..],
            &boxed(b"pitm", &[0, 0, 0, 0, 0, 1]),
            &boxed(b"iinf", &iinf),
            &boxed(b"iprp", &iprp),
            &boxed(b"iloc", &iloc),
            &boxed(b"idat", &pieces.concat()),
        ]
        .concat();
        if let Some(to) = linked_to {
            let link = [&[0, 2, 0, 1][..], &to.to_be_bytes()].concat();
            let links = [&[0; 4][..], &boxed(b"cdsc", &link)].concat();
            meta.extend_from_slice(&boxed(b"iref", &links));
        }
        [
            boxed(b"ftyp", b"heic\0\0\0\0mif1heic"),
            boxed(b"meta", &meta),
        ]
        .concat()
    }

    #[test]
    fn the_exif_block_is_found_whole_in_one_or_several_pieces() -> Result<(), Error> {
        let marked = [&[0, 0, 0, 6][..], b"Exif\0\0", TIFF].concat();
        assert_eq!(exif(&photo(&[&marked], Some(1)))?.as_deref(), Some(TIFF));
        let (a, b) = marked.split_at(13);
        assert_eq!(exif(&photo(&[a, b], Some(1)))?.as_deref(), Some(TIFF));
        // Without the link, with a distance of zero, and with the marker not counted.
        let bare = [&[0; 4][..], TIFF].concat();
        assert_eq!(exif(&photo(&[&bare], None))?.as_deref(), Some(TIFF));
        let uncounted = [&[0; 4][..], b"Exif\0\0", TIFF].concat();
        assert_eq!(exif(&photo(&[&uncounted], Some(1)))?.as_deref(), Some(TIFF));
        Ok(())
    }

    #[test]
    fn another_pictures_exif_block_is_not_this_photos() -> Result<(), Error> {
        let bare = [&[0; 4][..], TIFF].concat();
        assert_eq!(exif(&photo(&[&bare], Some(7)))?, None);
        Ok(())
    }

    #[test]
    fn the_size_is_the_upright_one() -> Result<(), Error> {
        assert_eq!(dimensions(&photo(&[&[0; 4]], None))?, (300, 400));
        Ok(())
    }

    #[test]
    fn claims_beyond_the_file_are_refused() {
        let far = [&[0, 0, 1, 0][..], TIFF].concat();
        assert!(exif(&photo(&[&far], Some(1))).is_err());
        assert!(exif(&photo(&[&[0, 0, 0, 0, 1, 2, 3, 4]], Some(1))).is_err());
        let large = vec![0; MAX_EXIF + 1];
        assert!(exif(&photo(&[&large], Some(1))).is_err());
        let many = vec![&[0u8][..]; MAX_EXTENTS + 1];
        assert!(exif(&photo(&many, Some(1))).is_err());
        for other in [&b""[..], b"\0\0\0\x14ftypmp42\0\0\0\0isom", b"not a photo"] {
            assert!(exif(other).is_err());
            assert!(!is_heif(other));
        }
    }

    #[test]
    fn a_copy_cut_inside_its_pictures_is_incomplete() {
        let photo = include_bytes!("../../scans/src/photo-probe.heic");
        assert_eq!(dimensions(photo), Ok((64, 64)));
        assert!(!incomplete(photo));
        assert!(incomplete(&photo[..photo.len() - 1]));
    }

    /// Every cut and every changed byte gives an answer or an error, never a panic.
    #[test]
    fn damaged_containers_always_answer() {
        let marked = [&[0, 0, 0, 6][..], b"Exif\0\0", TIFF].concat();
        let whole = photo(&[&marked], Some(1));
        for end in 0..whole.len() {
            let cut = &whole[..end];
            let _ = (exif(cut), dimensions(cut), incomplete(cut));
        }
        for at in 0..whole.len() {
            for value in [0, 1, 0x7f, 0x80, 0xff] {
                let mut changed = whole.clone();
                changed[at] = value;
                let _ = (exif(&changed), dimensions(&changed), incomplete(&changed));
            }
        }
    }
}
