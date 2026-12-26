//! TIFF Group 3: tiff's fax feature only implements Group 4. Reuse hayro's bounded row decoder.
use crate::{Error, buffer, failed};
use hayro_ccitt::{DecodeSettings, Decoder, DecoderContext, EncodingMode};
use std::io::Cursor;
use tiff::{decoder::Decoder as Tiff, tags::Tag};

struct Rows<'a> {
    pixels: &'a mut [u8],
    width: usize,
    white: u8,
    written: usize,
    invalid: bool,
}

impl Decoder for Rows<'_> {
    fn push_row(&mut self, changes: &[u32]) {
        let Some(row) = self.pixels.chunks_exact_mut(self.width).nth(self.written) else {
            self.invalid = true;
            return;
        };
        let mut start = 0;
        let mut color = self.white;
        for end in changes
            .iter()
            .map(|&n| n as usize)
            .chain(std::iter::once(self.width))
        {
            if end < start || end > self.width {
                self.invalid = true;
                return;
            }
            row[start..end].fill(color);
            start = end;
            color ^= 255;
        }
        self.written += 1;
    }
}

pub(crate) fn group3(
    bytes: &[u8],
    decoder: &mut Tiff<Cursor<&[u8]>>,
    width: u32,
    height: u32,
    size: usize,
) -> Result<Vec<u8>, Error> {
    let invalid = || failed("invalid Group 3 TIFF strips");
    let options = decoder
        .find_tag_unsigned::<u32>(Tag::Unknown(292))
        .map_err(|_| invalid())?
        .unwrap_or(0);
    if options & !5 != 0 {
        return Err(failed("unsupported Group 3 TIFF options"));
    }
    let fill = decoder
        .find_tag_unsigned::<u16>(Tag::FillOrder)
        .map_err(|_| invalid())?
        .unwrap_or(1);
    if !matches!(fill, 1 | 2) {
        return Err(invalid());
    }
    let photo = decoder
        .get_tag_unsigned::<u16>(Tag::PhotometricInterpretation)
        .map_err(|_| invalid())?;
    if photo > 1 {
        return Err(invalid());
    }
    let rows = decoder
        .find_tag_unsigned::<u32>(Tag::RowsPerStrip)
        .map_err(|_| invalid())?
        .unwrap_or(height);
    if rows == 0 {
        return Err(invalid());
    }
    let offsets = decoder
        .get_tag_u64_vec(Tag::StripOffsets)
        .map_err(|_| invalid())?;
    let lengths = decoder
        .get_tag_u64_vec(Tag::StripByteCounts)
        .map_err(|_| invalid())?;
    if offsets.len() != height.div_ceil(rows) as usize || offsets.len() != lengths.len() {
        return Err(invalid());
    }
    let mut pixels = buffer(size)?;
    let mut y = 0u32;
    for (&offset, &length) in offsets.iter().zip(&lengths) {
        let start = usize::try_from(offset).map_err(|_| invalid())?;
        let end = usize::try_from(offset.checked_add(length).ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        let data = bytes.get(start..end).ok_or_else(invalid)?;
        let reversed;
        let data = if fill == 2 {
            let mut out = buffer(data.len())?;
            for (out, byte) in out.iter_mut().zip(data) {
                *out = byte.reverse_bits();
            }
            reversed = out;
            &reversed
        } else {
            data
        };
        let count = rows.min(height - y);
        let settings = DecodeSettings {
            columns: width,
            rows: count,
            end_of_block: false,
            end_of_line: true,
            rows_are_byte_aligned: options & 4 != 0,
            encoding: if options & 1 == 0 {
                EncodingMode::Group3_1D
            } else {
                EncodingMode::Group3_2D
            },
            strict: true,
        };
        let start = y as usize * width as usize;
        let end = start + count as usize * width as usize;
        let mut sink = Rows {
            pixels: &mut pixels[start..end],
            width: width as usize,
            white: if photo == 0 { 255 } else { 0 },
            written: 0,
            invalid: false,
        };
        hayro_ccitt::decode(data, &mut sink, &mut DecoderContext::new(settings))
            .map_err(|_| failed("cannot decode Group 3 TIFF pixels"))?;
        if sink.invalid || sink.written != count as usize {
            return Err(failed("incomplete Group 3 TIFF pixels"));
        }
        y += count;
    }
    Ok(pixels)
}
