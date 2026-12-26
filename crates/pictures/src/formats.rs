use crate::{
    ColorPixels, Error, Pixels, Settings, area, buffer, exif, failed, fax, gray, orient,
    orient_samples,
};
use std::io::Cursor;
use tiff::decoder::{Decoder as Tiff, DecodingResult};
use tiff::tags::Tag;
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

pub(crate) fn jpeg_header(bytes: &[u8]) -> Result<JpegDecoder<ZCursor<&[u8]>>, Error> {
    let options = DecoderOptions::new_safe()
        .set_max_width(u16::MAX as usize)
        .set_max_height(u16::MAX as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder
        .decode_headers()
        .map_err(|_| failed("invalid JPEG header"))?;
    Ok(decoder)
}

struct RawJpeg {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    orientation: u16,
    notes: String,
}

fn jpeg_samples(bytes: &[u8], settings: Settings) -> Result<RawJpeg, Error> {
    let mut decoder = jpeg_header(bytes)?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| failed("missing JPEG dimensions"))?;
    let (width, height) = (width as u32, height as u32);
    let size = area(width, height, settings)?;
    let (orientation, notes) = match decoder
        .exif()
        .map(|data| exif::orientation(data))
        .transpose()
    {
        Ok(value) => (value.unwrap_or(1), String::new()),
        Err(error) => {
            if crate::plant("pictures-exif-refused") {
                return Err(error);
            }
            (1, "malformed EXIF; decoded unturned".into())
        }
    };
    let len = decoder
        .output_buffer_size()
        .ok_or_else(|| failed("invalid JPEG output size"))?;
    if len
        != size
            .checked_mul(3)
            .ok_or_else(|| failed("JPEG output size overflow"))?
    {
        return Err(failed("unexpected JPEG output layout"));
    }
    let mut rgb = buffer(len)?;
    decoder
        .decode_into(&mut rgb)
        .map_err(|_| failed("cannot decode JPEG pixels"))?;
    Ok(RawJpeg {
        width,
        height,
        rgb,
        orientation,
        notes,
    })
}

/// Its pixels as stored, and how they are turned.
pub(crate) fn color_jpeg(bytes: &[u8], settings: Settings) -> Result<(ColorPixels, u16), Error> {
    let RawJpeg {
        width,
        height,
        rgb,
        orientation,
        notes,
    } = jpeg_samples(bytes, settings)?;
    let page = ColorPixels {
        width,
        height,
        rgb,
        notes,
    };
    Ok((page, orientation))
}

pub(crate) fn jpeg(bytes: &[u8], settings: Settings) -> Result<Pixels, Error> {
    let RawJpeg {
        width,
        height,
        rgb,
        orientation,
        notes,
    } = jpeg_samples(bytes, settings)?;
    let mut pixels = buffer(rgb.len() / 3)?;
    for (out, rgb) in pixels.iter_mut().zip(rgb.as_chunks::<3>().0) {
        *out = gray(rgb[0], rgb[1], rgb[2]);
    }
    orient(
        Pixels {
            width,
            height,
            gray: pixels,
            notes,
        },
        orientation,
    )
}

pub(crate) fn png_header(bytes: &[u8]) -> Result<(u32, u32), Error> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    let info = decoder
        .read_header_info()
        .map_err(|_| failed("invalid PNG header"))?;
    Ok((info.width, info.height))
}

struct RawPng {
    width: u32,
    height: u32,
    samples: usize,
    color: png::ColorType,
    wide_gray: bool,
    raw: Vec<u8>,
}
fn png_samples(bytes: &[u8], settings: Settings) -> Result<RawPng, Error> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    let header = decoder
        .read_header_info()
        .map_err(|_| failed("invalid PNG header"))?;
    let (width, height) = (header.width, header.height);
    let wide_gray = header.bit_depth == png::BitDepth::Sixteen
        && header.color_type == png::ColorType::Grayscale;
    let size = area(width, height, settings)?;
    // Integer grey uses the full 16-bit range; colour channels retain the PNG high byte.
    let strip = if wide_gray {
        png::Transformations::IDENTITY
    } else {
        png::Transformations::STRIP_16
    };
    decoder.set_transformations(png::Transformations::EXPAND | strip);
    let mut reader = decoder
        .read_info()
        .map_err(|_| failed("invalid PNG metadata"))?;
    let len = reader
        .output_buffer_size()
        .ok_or_else(|| failed("PNG output size overflow"))?;
    if len
        > size
            .checked_mul(4)
            .ok_or_else(|| failed("PNG output size overflow"))?
    {
        return Err(failed("unexpected PNG output layout"));
    }
    let mut raw = buffer(len)?;
    let info = reader
        .next_frame(&mut raw)
        .map_err(|_| failed("cannot decode PNG pixels"))?;
    let samples = info.color_type.samples() * if wide_gray { 2 } else { 1 };
    if raw.len() != size * samples {
        return Err(failed("unexpected PNG output layout"));
    }
    Ok(RawPng {
        width,
        height,
        samples,
        color: info.color_type,
        wide_gray,
        raw,
    })
}

/// How many times more points than usual a picture may have that is made smaller row by row.
const VAST: u64 = 4;
/// A picture with more points than may be held at once, each block of them as one.
fn thinned_png(bytes: &[u8], settings: Settings) -> Result<crate::Shown, Error> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|_| failed("invalid PNG metadata"))?;
    let (width, height, woven) = (
        reader.info().width as usize,
        reader.info().height as usize,
        reader.info().interlaced,
    );
    let points = width as u64 * height as u64;
    if woven || points > settings.max_pixels.saturating_mul(VAST) {
        return Err(Error::OverPixels);
    }
    let mut step = 2;
    while (width.div_ceil(step) as u64) * (height.div_ceil(step) as u64) > settings.max_pixels / 4 {
        step += 1;
    }
    let (wide, high) = (width.div_ceil(step), height.div_ceil(step));
    let mut rgba = buffer(wide * high * 4)?;
    let mut sums = vec![[0_u32; 5]; wide];
    let samples = reader.output_color_type().0.samples();
    let mut y = 0;
    while let Some(row) = reader
        .next_row()
        .map_err(|_| failed("cannot decode PNG pixels"))?
    {
        for (x, p) in row.data().chunks_exact(samples).enumerate() {
            let [r, g, b, a] = match *p {
                [g] => [g, g, g, 255],
                [g, a] => [g, g, g, a],
                [r, g, b] => [r, g, b, 255],
                [r, g, b, a] => [r, g, b, a],
                _ => return Err(failed("unsupported PNG colour type")),
            };
            let Some(sum) = sums.get_mut(x / step) else {
                break;
            };
            // A clear point says nothing about the colour.
            for (s, c) in sum.iter_mut().zip([r, g, b]) {
                *s += u32::from(c) * u32::from(a);
            }
            sum[3] += u32::from(a);
            sum[4] += 1;
        }
        y += 1;
        if y % step == 0 || y == height {
            let from = (y - 1) / step * wide * 4;
            let Some(out) = rgba.get_mut(from..from + wide * 4) else {
                break;
            };
            for (out, sum) in out.as_chunks_mut::<4>().0.iter_mut().zip(&mut sums) {
                let thick = sum[3].max(1);
                *out = [
                    (sum[0] / thick) as u8,
                    (sum[1] / thick) as u8,
                    (sum[2] / thick) as u8,
                    (sum[3] / sum[4].max(1)) as u8,
                ];
                *sum = [0; 5];
            }
        }
    }
    if y != height {
        return Err(failed("cannot decode PNG pixels"));
    }
    Ok(crate::Shown {
        width: wide as u32,
        height: high as u32,
        rgba,
    })
}

/// With its clear parts as they are, for showing it on what lies behind.
pub(crate) fn clear_png(bytes: &[u8], settings: Settings) -> Result<crate::Shown, Error> {
    let (w, h) = png_header(bytes)?;
    if matches!(area(w, h, settings), Err(Error::OverPixels))
        && !crate::plant("pictures-vast-refused")
    {
        return thinned_png(bytes, settings);
    }
    let RawPng {
        width,
        height,
        samples,
        color,
        raw,
        ..
    } = png_samples(bytes, settings)?;
    let mut rgba = buffer((raw.len() / samples).checked_mul(4).ok_or(Error::Memory)?)?;
    for (out, p) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(raw.chunks_exact(samples))
    {
        *out = match color {
            // Of sixteen bits the first eight.
            png::ColorType::Grayscale => [p[0], p[0], p[0], 255],
            png::ColorType::GrayscaleAlpha => [p[0], p[0], p[0], p[1]],
            png::ColorType::Rgb => [p[0], p[1], p[2], 255],
            png::ColorType::Rgba => [p[0], p[1], p[2], p[3]],
            _ => return Err(failed("unsupported PNG colour type")),
        };
    }
    Ok(crate::Shown {
        width,
        height,
        rgba,
    })
}

pub(crate) fn color_png(bytes: &[u8], settings: Settings) -> Result<ColorPixels, Error> {
    let RawPng {
        width,
        height,
        samples,
        color,
        wide_gray,
        raw,
    } = png_samples(bytes, settings)?;
    let mut rgb = buffer((raw.len() / samples).checked_mul(3).ok_or(Error::Memory)?)?;
    for (out, p) in rgb
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(raw.chunks_exact(samples))
    {
        let (channels, alpha) = match color {
            png::ColorType::Grayscale if wide_gray => {
                ([scale16(u16::from_be_bytes([p[0], p[1]])); 3], 255)
            }
            png::ColorType::Grayscale => ([p[0]; 3], 255),
            png::ColorType::GrayscaleAlpha => ([p[0]; 3], p[1]),
            png::ColorType::Rgb => ([p[0], p[1], p[2]], 255),
            png::ColorType::Rgba => ([p[0], p[1], p[2]], p[3]),
            _ => return Err(failed("unsupported PNG colour type")),
        };
        let a = u16::from(alpha);
        for (x, c) in out.iter_mut().zip(channels) {
            *x = ((u16::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
    }
    Ok(ColorPixels {
        width,
        height,
        rgb,
        notes: String::new(),
    })
}

pub(crate) fn png(bytes: &[u8], settings: Settings) -> Result<Pixels, Error> {
    let RawPng {
        width,
        height,
        samples,
        color,
        wide_gray,
        raw,
    } = png_samples(bytes, settings)?;
    let mut pixels = buffer(raw.len() / samples)?;
    for (out, pixel) in pixels.iter_mut().zip(raw.chunks_exact(samples)) {
        *out = match color {
            png::ColorType::Grayscale if wide_gray => {
                scale16(u16::from_be_bytes([pixel[0], pixel[1]]))
            }
            png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => pixel[0],
            png::ColorType::Rgb | png::ColorType::Rgba => gray(pixel[0], pixel[1], pixel[2]),
            _ => return Err(failed("unsupported PNG colour type")),
        };
    }
    Ok(Pixels {
        width,
        height,
        gray: pixels,
        notes: String::new(),
    })
}

pub(super) fn tiff_header(bytes: &[u8]) -> Result<Tiff<Cursor<&[u8]>>, Error> {
    Tiff::new(Cursor::new(bytes)).map_err(|_| failed("invalid TIFF directory"))
}

pub(crate) fn tiff_count(bytes: &[u8]) -> Result<usize, Error> {
    let mut decoder = tiff_header(bytes)?;
    let mut count = 1;
    while decoder.more_images() {
        decoder
            .next_image()
            .map_err(|_| failed("invalid or cyclic TIFF directories"))?;
        count += 1;
    }
    Ok(count)
}

pub(super) fn tiff_orientation(decoder: &mut Tiff<Cursor<&[u8]>>) -> Result<u16, Error> {
    let orientation = decoder
        .find_tag_unsigned::<u16>(Tag::Orientation)
        .map_err(|_| failed("invalid TIFF orientation"))?
        .unwrap_or(1);
    if !(1..=8).contains(&orientation) {
        return Err(failed("invalid TIFF orientation"));
    }
    Ok(orientation)
}

/// The one selected directory, shared by ordinary recognition and display.
pub(super) struct TiffSheet<'a> {
    bytes: &'a [u8],
    decoder: Tiff<Cursor<&'a [u8]>>,
    width: u32,
    height: u32,
    size: usize,
    orientation: u16,
    color: tiff::ColorType,
    compression: Option<u16>,
}

pub(super) fn tiff_sheet(
    bytes: &[u8],
    number: usize,
    settings: Settings,
) -> Result<TiffSheet<'_>, Error> {
    let mut decoder = tiff_header(bytes)?;
    for _ in 1..number {
        if !decoder.more_images() {
            return Err(failed("page number out of range"));
        }
        decoder
            .next_image()
            .map_err(|_| failed("invalid or cyclic TIFF directories"))?;
    }
    let (width, height) = decoder
        .dimensions()
        .map_err(|_| failed("missing TIFF dimensions"))?;
    let size = area(width, height, settings)?;
    let orientation = tiff_orientation(&mut decoder)?;
    let color = decoder
        .colortype()
        .map_err(|_| failed("unsupported TIFF colour type"))?;
    let compression = decoder
        .find_tag_unsigned::<u16>(Tag::Compression)
        .map_err(|_| failed("invalid TIFF compression tag"))?;
    Ok(TiffSheet {
        bytes,
        decoder,
        width,
        height,
        size,
        orientation,
        color,
        compression,
    })
}

/// Opaque stored RGB samples, with the same physical orientation as the gray page.
/// Other layouts keep their existing gray renderer, without decoding this image twice.
pub(super) fn tiff_rgb(sheet: &mut TiffSheet<'_>) -> Result<Option<ColorPixels>, Error> {
    if sheet.color != tiff::ColorType::RGB(8) || sheet.compression == Some(3) {
        return Ok(None);
    }
    let raw = sheet
        .decoder
        .read_image()
        .map_err(|_| failed("cannot decode TIFF pixels"))?;
    let DecodingResult::U8(rgb) = raw else {
        return Err(failed("unsupported TIFF sample representation"));
    };
    let (samples, tail) = rgb.as_chunks::<3>();
    if !tail.is_empty() || samples.len() != sheet.size {
        return Err(failed("unexpected TIFF RGB layout"));
    }
    let (width, height, rgb) =
        orient_samples::<3>(sheet.width, sheet.height, rgb, sheet.orientation)?;
    Ok(Some(ColorPixels {
        width,
        height,
        rgb,
        notes: String::new(),
    }))
}

pub(super) fn tiff_gray(sheet: TiffSheet<'_>) -> Result<Pixels, Error> {
    let TiffSheet {
        bytes,
        mut decoder,
        width,
        height,
        size,
        orientation,
        color,
        compression,
    } = sheet;
    if compression == Some(3) {
        if color != tiff::ColorType::Gray(1) {
            return Err(failed("unsupported Group 3 TIFF sample layout"));
        }
        let pixels = fax::group3(bytes, &mut decoder, width, height, size)?;
        return orient(
            Pixels {
                width,
                height,
                gray: pixels,
                notes: String::new(),
            },
            orientation,
        );
    }
    for (fault, reject) in [
        (
            "pictures-palette-refused",
            matches!(color, tiff::ColorType::Palette(_)),
        ),
        (
            "pictures-cmyk-refused",
            matches!(color, tiff::ColorType::CMYK(_)),
        ),
        (
            "pictures-float-refused",
            matches!(color, tiff::ColorType::Gray(32)),
        ),
        (
            "pictures-alpha-refused",
            matches!(color, tiff::ColorType::Multiband { num_samples: 2, .. }),
        ),
    ] {
        if reject && crate::plant(fault) {
            return Err(failed("planted unsupported TIFF layout"));
        }
    }
    let palette = if let tiff::ColorType::Palette(bits @ (1 | 2 | 4 | 8)) = color {
        let palette = decoder
            .get_tag_u16_vec(Tag::ColorMap)
            .map_err(|_| failed("invalid TIFF palette"))?;
        if palette.len() != 3 * (1usize << bits) {
            return Err(failed("invalid TIFF palette size"));
        }
        Some(palette)
    } else {
        None
    };
    let raw = decoder
        .read_image()
        .map_err(|_| failed("cannot decode TIFF pixels"))?;
    let mut pixels = buffer(size)?;
    match (color, raw) {
        (tiff::ColorType::Gray(16), DecodingResult::U16(raw)) => {
            if raw.len() != size {
                return Err(failed("unexpected TIFF output layout"));
            }
            for (out, sample) in pixels.iter_mut().zip(raw) {
                *out = scale16(sample);
            }
        }
        (tiff::ColorType::Gray(32), DecodingResult::F32(raw)) => {
            if raw.len() != size {
                return Err(failed("unexpected TIFF output layout"));
            }
            for (out, sample) in pixels.iter_mut().zip(raw) {
                *out = sample as u8;
            }
        }
        (tiff::ColorType::Palette(bits @ (1 | 2 | 4 | 8)), DecodingResult::U8(raw)) => {
            let palette = palette.ok_or_else(|| failed("missing TIFF palette"))?;
            let entries = 1usize << bits;
            let row_len = (width as usize * usize::from(bits)).div_ceil(8);
            if raw.len() != row_len * height as usize {
                return Err(failed("unexpected TIFF palette layout"));
            }
            let mask = (1u16 << bits) - 1;
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let bit = x * usize::from(bits);
                    let index = usize::from(
                        (u16::from(raw[y * row_len + bit / 8])
                            >> (8 - usize::from(bits) - bit % 8))
                            & mask,
                    );
                    pixels[y * width as usize + x] = gray(
                        (palette[index] >> 8) as u8,
                        (palette[entries + index] >> 8) as u8,
                        (palette[2 * entries + index] >> 8) as u8,
                    );
                }
            }
        }
        (tiff::ColorType::Gray(bits @ (1 | 2 | 4)), DecodingResult::U8(raw)) => {
            let row_len = (width as usize * usize::from(bits)).div_ceil(8);
            if raw.len() != row_len * height as usize {
                return Err(failed("unexpected TIFF bit layout"));
            }
            let mask = (1u8 << bits) - 1;
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let bit = x * usize::from(bits);
                    let sample =
                        (raw[y * row_len + bit / 8] >> (8 - usize::from(bits) - bit % 8)) & mask;
                    pixels[y * width as usize + x] = sample * (255 / mask);
                }
            }
        }
        (color, DecodingResult::U8(raw)) if color.bit_depth() == 8 => {
            let samples = usize::from(color.num_samples());
            if raw.len() != size * samples {
                return Err(failed("unexpected TIFF output layout"));
            }
            for (out, pixel) in pixels.iter_mut().zip(raw.chunks_exact(samples)) {
                *out = match color {
                    tiff::ColorType::Gray(_) | tiff::ColorType::GrayA(_) => pixel[0],
                    tiff::ColorType::RGB(_) | tiff::ColorType::RGBA(_) => {
                        gray(pixel[0], pixel[1], pixel[2])
                    }
                    tiff::ColorType::CMYK(_) => {
                        let channel = |c: u8| {
                            (((255 - u32::from(c)) * (255 - u32::from(pixel[3])) + 127) / 255) as u8
                        };
                        gray(channel(pixel[0]), channel(pixel[1]), channel(pixel[2]))
                    }
                    tiff::ColorType::Multiband { num_samples: 2, .. } => pixel[0],
                    _ => return Err(failed("unsupported TIFF colour type")),
                };
            }
        }
        _ => return Err(failed("unsupported TIFF sample representation")),
    }
    orient(
        Pixels {
            width,
            height,
            gray: pixels,
            notes: String::new(),
        },
        orientation,
    )
}

fn scale16(sample: u16) -> u8 {
    if crate::plant("pictures-gray16-clamped") {
        return sample.min(255) as u8;
    }
    ((u32::from(sample) * 255 + 32767) / 65535) as u8
}
