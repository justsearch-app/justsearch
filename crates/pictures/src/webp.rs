//! For reading words one static opaque photograph, never the first frame of an animation or hidden
//! alpha text. For showing also those: an animation as its first frame, clear parts on white.
use crate::{
    ColorPixels, Error, MAX_INPUT, Pixels, Settings, area, buffer, exif, failed, gray, orient,
    orient_samples, plant, shrink,
};
use image_webp::WebPDecoder;
use std::io::Cursor;

/// Any WebP picture, for showing it.
pub(crate) fn opened(bytes: &[u8]) -> Result<WebPDecoder<Cursor<&[u8]>>, Error> {
    WebPDecoder::new(Cursor::new(bytes)).map_err(|_| failed("invalid WebP header"))
}

pub(crate) fn header(bytes: &[u8]) -> Result<WebPDecoder<Cursor<&[u8]>>, Error> {
    let decoder = opened(bytes)?;
    if decoder.is_animated() {
        return Err(failed("animated WebP is not read"));
    }
    if decoder.has_alpha() {
        return Err(failed("WebP with an alpha channel is not read"));
    }
    Ok(decoder)
}

/// Which way up it was taken, and what is odd about how the file says so.
pub(crate) fn orientation(
    decoder: &mut WebPDecoder<Cursor<&[u8]>>,
) -> Result<(u16, String), Error> {
    // Orientation is the only metadata we need. Do not copy a large metadata chunk
    // just to draw a page. The containing helper also enforces its own memory and time limits.
    decoder.set_memory_limit(1 << 20);
    match decoder.exif_metadata() {
        Ok(Some(raw)) => Ok(
            match exif::orientation(raw.strip_prefix(b"Exif\0\0").unwrap_or(&raw)) {
                Ok(value) => (value, String::new()),
                Err(_) => (1, "malformed EXIF; decoded unturned".into()),
            },
        ),
        Ok(None) => Ok((1, String::new())),
        Err(_) => Err(failed(
            "cannot read WebP orientation within its metadata limit",
        )),
    }
}

/// Its pixels as stored, and how they are turned.
pub(crate) fn color(bytes: &[u8], settings: Settings) -> Result<(ColorPixels, u16), Error> {
    let mut decoder = header(bytes)?;
    let (width, height) = decoder.dimensions();
    let size = area(width, height, settings)?;
    let len = size
        .checked_mul(3)
        .ok_or_else(|| failed("WebP output size overflow"))?;
    if decoder.output_buffer_size() != Some(len) {
        return Err(failed("unexpected WebP output layout"));
    }
    let (orientation, notes) = orientation(&mut decoder)?;
    decoder.set_memory_limit(MAX_INPUT);
    let mut raw = buffer(len)?;
    decoder
        .read_image(&mut raw)
        .map_err(|_| failed("cannot decode WebP pixels within the reading limits"))?;
    Ok((
        ColorPixels {
            width,
            height,
            rgb: raw,
            notes,
        },
        orientation,
    ))
}

/// The picture, of an animation the first frame, with its clear parts, upright.
pub(crate) fn clear(bytes: &[u8], settings: Settings) -> Result<(u32, u32, Vec<u8>), Error> {
    let mut decoder = opened(bytes)?;
    let (width, height) = decoder.dimensions();
    let size = area(width, height, settings)?;
    let one = if decoder.has_alpha() { 4 } else { 3 };
    let len = size
        .checked_mul(4)
        .ok_or_else(|| failed("WebP output size overflow"))?;
    if decoder.output_buffer_size() != Some(size * one) {
        return Err(failed("unexpected WebP output layout"));
    }
    let turned = orientation(&mut decoder)?.0;
    decoder.set_memory_limit(MAX_INPUT);
    let mut raw = buffer(size * one)?;
    decoder
        .read_image(&mut raw)
        .map_err(|_| failed("cannot decode WebP pixels within the reading limits"))?;
    let rgba = if one == 4 {
        raw
    } else {
        let mut all = buffer(len)?;
        for (out, p) in all
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(raw.as_chunks::<3>().0)
        {
            *out = [p[0], p[1], p[2], 255];
        }
        all
    };
    orient_samples::<4>(width, height, rgba, turned)
}

/// The same on white, made smaller than `most` pixels when it has more.
pub(crate) fn display(bytes: &[u8], settings: Settings, most: u64) -> Result<ColorPixels, Error> {
    let (width, height, rgba) = clear(bytes, settings)?;
    let mut rgb = buffer(rgba.len() / 4 * 3)?;
    for (out, p) in rgb
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(rgba.as_chunks::<4>().0)
    {
        let cover = if plant("clear-webp-on-black") {
            255
        } else {
            u16::from(p[3])
        };
        *out = [p[0], p[1], p[2]]
            .map(|v| ((u16::from(v) * cover + 255 * (255 - cover) + 127) / 255) as u8);
    }
    let mut page = ColorPixels {
        width,
        height,
        rgb,
        notes: String::new(),
    };
    shrink(&mut page, most);
    Ok(page)
}

pub(crate) fn page(bytes: &[u8], settings: Settings) -> Result<Pixels, Error> {
    let (img, orientation) = color(bytes, settings)?;
    let mut pixels = buffer(img.rgb.len() / 3)?;
    for (out, rgb) in pixels.iter_mut().zip(img.rgb.as_chunks::<3>().0) {
        *out = gray(rgb[0], rgb[1], rgb[2]);
    }
    drop(img.rgb);
    orient(
        Pixels {
            width: img.width,
            height: img.height,
            gray: pixels,
            notes: img.notes,
        },
        orientation,
    )
}
