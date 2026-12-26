//! Pictures inside a document, for showing them where they stand: with their clear parts, and
//! also the two old kinds that recognition never reads. Nothing here is used for reading words.
use crate::{DisplayPage, display_page};
use crate::{Error, Kind, Settings, area, buffer, failed, formats, kind, webp};

/// Red, green, blue and cover, with the colour not mixed with what lies under it.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn shown(bytes: &[u8], settings: Settings) -> Result<Shown, Error> {
    if bytes.starts_with(b"GIF8") {
        return gif(bytes, settings);
    }
    if bytes.starts_with(b"BM") {
        return bmp(bytes, settings);
    }
    if matches!(kind(bytes)?, Kind::Png) {
        return formats::clear_png(bytes, settings);
    }
    if matches!(kind(bytes)?, Kind::Webp) {
        let (width, height, rgba) = webp::clear(bytes, settings)?;
        return Ok(Shown {
            width,
            height,
            rgba,
        });
    }
    let (width, height, samples, one) = match display_page(bytes, 1, settings)? {
        DisplayPage::Color(p) => (p.width, p.height, p.rgb, 3),
        DisplayPage::Gray(p) => (p.width, p.height, p.gray, 1),
    };
    let mut rgba = buffer(samples.len() / one * 4)?;
    for (out, p) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(samples.chunks_exact(one))
    {
        *out = [p[0], p[p.len() / 2], p[p.len() - 1], 255];
    }
    Ok(Shown {
        width,
        height,
        rgba,
    })
}

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (a, b) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| failed("picture ends early"))?;
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    /// The parts of a GIF block, each with its length before it, up to an empty one.
    fn parts(&mut self) -> Result<Vec<u8>, Error> {
        let mut all = Vec::new();
        loop {
            let n = self.u8()?;
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(self.take(n.into())?);
        }
    }
}

/// The first picture of a GIF.
fn gif(bytes: &[u8], settings: Settings) -> Result<Shown, Error> {
    let mut input = Bytes(bytes);
    input.take(6)?;
    let (width, height) = (input.u16()?, input.u16()?);
    let flags = input.u8()?;
    input.take(2)?;
    let colors = |input: &mut Bytes<'_>, flags: u8| -> Result<Vec<[u8; 3]>, Error> {
        let n = 2usize << (flags & 7);
        Ok(input.take(n * 3)?.as_chunks::<3>().0.to_vec())
    };
    let shared = if flags & 128 != 0 {
        colors(&mut input, flags)?
    } else {
        Vec::new()
    };
    let size = area(width.into(), height.into(), settings)?;
    let mut rgba = buffer(size * 4)?;
    let mut clear = None;
    loop {
        match input.u8()? {
            0x21 => {
                let label = input.u8()?;
                let part = input.parts()?;
                if label == 0xf9 && part.len() >= 4 {
                    clear = (part[0] & 1 != 0).then_some(part[3]);
                }
            }
            0x2c => {
                let (left, top) = (usize::from(input.u16()?), usize::from(input.u16()?));
                let (w, h) = (usize::from(input.u16()?), usize::from(input.u16()?));
                let flags = input.u8()?;
                let own = if flags & 128 != 0 {
                    colors(&mut input, flags)?
                } else {
                    shared
                };
                let bits = input.u8()?;
                if !(1..=8).contains(&bits) {
                    return Err(failed("GIF code size"));
                }
                area(w as u32, h as u32, settings)?;
                let mut points = buffer(w * h)?;
                let coded = input.parts()?;
                unpacked(&coded, bits.into(), &mut points);
                let rows: Vec<usize> = if flags & 64 != 0 {
                    [(0, 8), (4, 8), (2, 4), (1, 2)]
                        .iter()
                        .flat_map(|(from, step)| (*from..h).step_by(*step))
                        .collect()
                } else {
                    (0..h).collect()
                };
                for (row, y) in points.chunks_exact(w.max(1)).zip(rows) {
                    for (x, &p) in row.iter().enumerate() {
                        let (x, y) = (left + x, top + y);
                        if x >= width.into() || y >= height.into() || clear == Some(p) {
                            continue;
                        }
                        let [r, g, b] = own.get(usize::from(p)).copied().unwrap_or_default();
                        let at = (y * usize::from(width) + x) * 4;
                        rgba[at..at + 4].copy_from_slice(&[r, g, b, 255]);
                    }
                }
                return Ok(Shown {
                    width: width.into(),
                    height: height.into(),
                    rgba,
                });
            }
            _ => return Err(failed("GIF without a picture")),
        }
    }
}
/// The codes of a GIF, as far as they are whole.
fn unpacked(coded: &[u8], bits: u32, out: &mut [u8]) {
    let (clear, end) = (1usize << bits, (1usize << bits) + 1);
    // What each code stands for: the code before it and its last value.
    let mut table: Vec<(u16, u8)> = Vec::with_capacity(4096);
    let start = |table: &mut Vec<(u16, u8)>| {
        table.clear();
        table.extend((0..clear + 2).map(|v| (u16::MAX, v as u8)));
    };
    start(&mut table);
    let (mut width, mut held, mut have) = (bits + 1, 0u32, 0u32);
    let mut last: Option<usize> = None;
    let mut done = 0;
    let mut word = Vec::with_capacity(4096);
    for &byte in coded {
        held |= u32::from(byte) << have;
        have += 8;
        while have >= width {
            let code = (held & ((1 << width) - 1)) as usize;
            held >>= width;
            have -= width;
            if code == clear {
                start(&mut table);
                width = bits + 1;
                last = None;
                continue;
            }
            if code == end || done >= out.len() {
                return;
            }
            let known = code < table.len();
            let Some(mut at) = (if known { Some(code) } else { last }) else {
                return;
            };
            word.clear();
            loop {
                let (before, value) = table[at];
                word.push(value);
                if before == u16::MAX {
                    break;
                }
                at = before.into();
            }
            let first = word.last().copied().unwrap_or_default();
            for &v in word.iter().rev().chain((!known).then_some(&first)) {
                if let Some(p) = out.get_mut(done) {
                    *p = v;
                    done += 1;
                }
            }
            if let Some(before) = last
                && table.len() < 4096
            {
                table.push((before as u16, first));
                if table.len() == 1 << width && width < 12 {
                    width += 1;
                }
            }
            last = Some(code);
        }
    }
}

/// A bitmap of Windows without its own packing, or with the simplest one left out.
fn bmp(bytes: &[u8], settings: Settings) -> Result<Shown, Error> {
    let mut input = Bytes(bytes);
    input.take(10)?;
    let at = input.u32()? as usize;
    bitmap(
        input.0,
        Some(bytes.get(at..).ok_or_else(|| failed("bitmap ends early"))?),
        settings,
    )
}
/// The same without the head of a file, as metafiles hold it: `from` starts at its description.
pub fn bitmap(from: &[u8], points: Option<&[u8]>, settings: Settings) -> Result<Shown, Error> {
    let mut input = Bytes(from);
    let head = input.u32()? as usize;
    if !(40..=124).contains(&head) {
        return Err(failed("old bitmap"));
    }
    let (w, h) = (input.u32()? as i32, input.u32()? as i32);
    input.take(2)?;
    let bits = input.u16()?;
    let packing = input.u32()?;
    input.take(12)?;
    let used = input.u32()? as usize;
    input.take(4)?;
    let masked = packing == 3 && matches!(bits, 16 | 32);
    if !(packing == 0 || masked) || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) || w <= 0 {
        return Err(failed("bitmap layout"));
    }
    let (width, height) = (w as usize, h.unsigned_abs() as usize);
    let size = area(width as u32, height as u32, settings)?;
    let mut masks = if bits == 16 {
        [0x7c00, 0x03e0, 0x001f]
    } else {
        [0xff_0000, 0xff00, 0xff]
    };
    if masked {
        let mut at = Bytes(from.get(40..).unwrap_or_default());
        masks = [at.u32()?, at.u32()?, at.u32()?];
    }
    let mut rest = Bytes(from);
    rest.take(head + if masked && head == 40 { 12 } else { 0 })?;
    let colors: Vec<[u8; 4]> = if bits <= 8 {
        let n = if used == 0 { 1 << bits } else { used.min(256) };
        rest.take(n * 4)?.as_chunks::<4>().0.to_vec()
    } else {
        rest.take(if used <= 256 { used * 4 } else { 0 })?;
        Vec::new()
    };
    let points = points.unwrap_or(rest.0);
    let stride = (width * usize::from(bits)).div_ceil(32) * 4;
    let mut rgba = buffer(size * 4)?;
    let part = |v: u32, mask: u32| {
        let shift = mask.trailing_zeros().min(31);
        let most = mask >> shift;
        ((u64::from((v & mask) >> shift) * 255) / u64::from(most.max(1))) as u8
    };
    for y in 0..height {
        let from = if h > 0 { height - 1 - y } else { y };
        let Some(row) = points.get(from * stride..(from + 1) * stride) else {
            continue;
        };
        for x in 0..width {
            let index = |bits: usize| {
                let v = row[x * bits / 8] >> (8 - bits - x * bits % 8);
                let [b, g, r, _] = colors
                    .get(usize::from(v) & ((1 << bits) - 1))
                    .copied()
                    .unwrap_or_default();
                [r, g, b]
            };
            let [r, g, b] = match bits {
                1 | 4 | 8 => index(bits.into()),
                16 => {
                    let v = u32::from(u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]));
                    masks.map(|m| part(v, m))
                }
                24 => [row[x * 3 + 2], row[x * 3 + 1], row[x * 3]],
                _ => {
                    let p = &row[x * 4..x * 4 + 4];
                    let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                    masks.map(|m| part(v, m))
                }
            };
            let at = (y * width + x) * 4;
            rgba[at..at + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Ok(Shown {
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_gif_keeps_its_colours_and_its_clear_point() -> Result<(), Error> {
        // Three points in a row: red, clear, blue.
        let gif = [
            &b"GIF89a"[..],
            &[3, 0, 1, 0, 0x81, 0, 0],
            &[255, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0],
            &[0x21, 0xf9, 4, 1, 0, 0, 1, 0],
            &[0x2c, 0, 0, 0, 0, 3, 0, 1, 0, 0, 2],
            // clear, 0, 1, 2, end in codes of three bits, then four.
            &[2, 0b01_000_100, 0b0101_0100, 0, 0x3b],
        ]
        .concat();
        let mut wanted = vec![0; 3];
        unpacked(&[0b01_000_100, 0b0101_0100], 2, &mut wanted);
        assert_eq!(wanted, [0, 1, 2]);
        let one = shown(&gif, Settings::default())?;
        assert_eq!((one.width, one.height), (3, 1));
        assert_eq!(one.rgba, [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255]);
        assert_eq!(
            shown(&gif, Settings { max_pixels: 2 }),
            Err(Error::OverPixels)
        );
        // Cut anywhere, it is refused or drawn as far as it goes, and never more.
        for end in 0..gif.len() {
            let _ = shown(&gif[..end], Settings::default());
        }
        Ok(())
    }

    #[test]
    fn a_bitmap_is_read_from_its_last_row() -> Result<(), Error> {
        let mut bmp = Vec::from(&b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0"[..]);
        for v in [1u32, 2] {
            bmp.extend(v.to_le_bytes());
        }
        bmp.extend([1, 0, 24, 0]);
        bmp.extend([0; 24]);
        bmp.extend([255, 0, 0, 0, 0, 0, 255, 0]);
        let one = shown(&bmp, Settings::default())?;
        assert_eq!(one.rgba, [255, 0, 0, 255, 0, 0, 255, 255]);
        for end in 0..bmp.len() {
            let _ = shown(&bmp[..end], Settings::default());
        }
        Ok(())
    }

    #[test]
    fn a_vast_png_is_made_smaller_while_it_is_read() -> Result<(), Error> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 8, 4);
        encoder.set_color(png::ColorType::Rgba);
        let row = [[255, 0, 0, 255]; 4].into_iter().chain([[0, 255, 0, 0]; 4]);
        let rows: Vec<u8> = row.flatten().collect::<Vec<u8>>().repeat(4);
        encoder
            .write_header()
            .and_then(|mut w| w.write_image_data(&rows))
            .map_err(|_| failed("test picture"))?;
        let small = shown(&bytes, Settings { max_pixels: 16 })?;
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(small.rgba, [255, 0, 0, 255, 0, 0, 0, 0]);
        // Beyond any measure it is still refused, and so is one that ends early.
        let vast = shown(&bytes, Settings { max_pixels: 5 });
        assert_eq!(vast, Err(Error::OverPixels));
        assert!(shown(&bytes[..bytes.len() - 30], Settings { max_pixels: 16 }).is_err());
        Ok(())
    }
    #[test]
    fn a_png_with_clear_parts_keeps_them() -> Result<(), Error> {
        let one = shown(
            include_bytes!("../tests/data/color.png"),
            Settings::default(),
        )?;
        assert_eq!((one.width, one.height), (2, 3));
        assert!(one.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        Ok(())
    }
}
