//! Signature-based JPEG, PNG, TIFF and static opaque WebP decoding for a bounded per-file helper.

mod exif;
mod facts;
mod fax;
mod formats;
mod heif;
mod jpeg_out;
mod plain_pixels;
mod shown;
mod webp;

pub use facts::{Shot, Taken, shot};
pub use jpeg_out::jpeg_of;
pub use shown::{Shown, bitmap, shown};
use std::fmt;

pub use heif::{incomplete as heif_incomplete, is_heif};

pub const MAX_INPUT: usize = 100 << 20;
pub const DEFAULT_MAX_PIXELS: u64 = 50_000_000;
/// A defensive bound on the page selected for drawing (a guess), not on counting.
pub const MAX_PAGES: usize = 16_384;

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub max_pixels: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_pixels: DEFAULT_MAX_PIXELS,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub gray: Vec<u8>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Memory,
    OverPixels,
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory => f.write_str("out of memory"),
            Self::OverPixels => f.write_str("over pixels"),
            Self::Failed(reason) => write!(f, "failed {reason}"),
        }
    }
}
impl std::error::Error for Error {}

fn failed(reason: &str) -> Error {
    Error::Failed(reason.into())
}

enum Kind {
    Jpeg,
    Png,
    Tiff,
    Webp,
    /// Listed, and drawn from what the system makes of it (scans, `photo`).
    Heif,
    Plain,
}

fn kind(bytes: &[u8]) -> Result<Kind, Error> {
    if bytes.len() > MAX_INPUT {
        return Err(failed("input exceeds 100 MiB"));
    }
    if bytes.starts_with(b"\xff\xd8") {
        Ok(Kind::Jpeg)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok(Kind::Png)
    } else if [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"]
        .iter()
        .any(|signature| bytes.starts_with(*signature))
    {
        Ok(Kind::Tiff)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Ok(Kind::Webp)
    } else if is_heif(bytes) {
        Ok(Kind::Heif)
    } else if bytes.starts_with(b"P5\n") || bytes.starts_with(b"P6\n") {
        Ok(Kind::Plain)
    } else {
        Err(unsupported())
    }
}

fn unsupported() -> Error {
    failed("unsupported image signature")
}

/// Large enough for a document photo. Inspect headers only, including
/// each directory of a TIFF. Exclude narrow banners and small icons.
pub fn document_pages(bytes: &[u8]) -> Result<Vec<usize>, Error> {
    let mut pages = Vec::new();
    let mut consider = |page, (w, h): (u32, u32)| {
        if w.min(h) >= 256 && w.max(h) >= 512 {
            pages.push(page);
        }
    };
    match kind(bytes)? {
        Kind::Jpeg => {
            let (w, h) = formats::jpeg_header(bytes)?
                .dimensions()
                .ok_or_else(|| failed("missing JPEG dimensions"))?;
            consider(1, (w as u32, h as u32));
        }
        Kind::Png => consider(1, formats::png_header(bytes)?),
        Kind::Webp => consider(1, webp::header(bytes)?.dimensions()),
        // Read only as files of their own (extract README, "iPhone photos").
        Kind::Heif | Kind::Plain => return Err(unsupported()),
        Kind::Tiff => {
            let mut decoder = formats::tiff_header(bytes)?;
            for page in 1..=MAX_PAGES {
                consider(
                    page,
                    decoder
                        .dimensions()
                        .map_err(|_| failed("missing TIFF dimensions"))?,
                );
                if !decoder.more_images() {
                    break;
                }
                decoder
                    .next_image()
                    .map_err(|_| failed("invalid TIFF directory"))?;
            }
        }
    }
    Ok(pages)
}

/// How large every page is once it is turned upright, from headers and directories only.
pub fn sizes(bytes: &[u8]) -> Result<Vec<(u32, u32)>, Error> {
    let upright = |(w, h): (u32, u32), turned: u16| {
        if turned >= 5 && !plant("whole-picture-size-unturned") {
            (h, w)
        } else {
            (w, h)
        }
    };
    match kind(bytes)? {
        Kind::Jpeg => {
            let decoder = formats::jpeg_header(bytes)?;
            let (w, h) = decoder
                .dimensions()
                .ok_or_else(|| failed("missing JPEG dimensions"))?;
            let turned = decoder.exif().and_then(|d| exif::orientation(d).ok());
            Ok(vec![upright((w as u32, h as u32), turned.unwrap_or(1))])
        }
        Kind::Png => Ok(vec![formats::png_header(bytes)?]),
        Kind::Webp => {
            let mut decoder = webp::opened(bytes)?;
            let turned = webp::orientation(&mut decoder)?.0;
            Ok(vec![upright(decoder.dimensions(), turned)])
        }
        Kind::Tiff => {
            let mut decoder = formats::tiff_header(bytes)?;
            let mut sizes = Vec::new();
            loop {
                let size = decoder
                    .dimensions()
                    .map_err(|_| failed("missing TIFF dimensions"))?;
                sizes.push(upright(size, formats::tiff_orientation(&mut decoder)?));
                if !decoder.more_images() || sizes.len() == MAX_PAGES {
                    return Ok(sizes);
                }
                decoder
                    .next_image()
                    .map_err(|_| failed("invalid or cyclic TIFF directories"))?;
            }
        }
        // As the system's program handed it over: upright already.
        Kind::Plain => Ok(vec![plain_pixels::dimensions(bytes)?]),
        Kind::Heif => Err(unsupported()),
    }
}

/// The same area average for every channel, including the last partial block at an edge.
pub fn reduce<const N: usize>(src: &[u8], w: usize, h: usize, step: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w.div_ceil(step) * h.div_ceil(step) * N);
    for y in (0..h).step_by(step) {
        let bottom = (y + step).min(h);
        for x in (0..w).step_by(step) {
            let right = (x + step).min(w);
            let mut sum = [0u64; N];
            for dy in y..bottom {
                let base = dy * w;
                for sample in src[(base + x) * N..(base + right) * N].as_chunks::<N>().0 {
                    for (total, &v) in sum.iter_mut().zip(sample) {
                        *total += u64::from(v);
                    }
                }
            }
            let count = ((bottom - y) * (right - x)) as u64;
            out.extend(sum.map(|s| (s / count) as u8));
        }
    }
    out
}

/// Counts pages from headers/directories without decoding their pixels.
pub fn page_count(bytes: &[u8]) -> Result<usize, Error> {
    match kind(bytes)? {
        Kind::Jpeg => {
            formats::jpeg_header(bytes)?;
            Ok(1)
        }
        Kind::Png => {
            formats::png_header(bytes)?;
            Ok(1)
        }
        Kind::Tiff => formats::tiff_count(bytes),
        Kind::Webp => webp::header(bytes).map(|_| 1),
        Kind::Heif => heif::dimensions(bytes).map(|_| 1),
        Kind::Plain => Err(unsupported()),
    }
}

/// Decodes just the requested one-based page; preceding TIFF pages are not decoded.
pub fn page(bytes: &[u8], number: usize, settings: Settings) -> Result<Pixels, Error> {
    let kind = kind(bytes)?;
    if number == 0 || number > MAX_PAGES {
        return Err(failed("page number out of range"));
    }
    match kind {
        Kind::Jpeg if number == 1 => formats::jpeg(bytes, settings),
        Kind::Png if number == 1 => formats::png(bytes, settings),
        Kind::Tiff => formats::tiff_gray(formats::tiff_sheet(bytes, number, settings)?),
        Kind::Webp if number == 1 => webp::page(bytes, settings),
        Kind::Plain if number == 1 => plain_pixels::page(bytes, settings),
        Kind::Heif => Err(unsupported()),
        _ => Err(failed("page number out of range")),
    }
}

/// An actual RGB picture, composited on the paper-white preview background.
#[derive(Debug, PartialEq, Eq)]
pub struct ColorPixels {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub notes: String,
}

/// Packed samples actually offered by a presentation renderer. Never infer RGB from gray.
pub enum DisplayPage {
    Gray(Pixels),
    Color(ColorPixels),
}

/// Made smaller than `most` pixels when it has more, and upright.
fn static_color(
    kind: Kind,
    bytes: &[u8],
    number: usize,
    settings: Settings,
    most: u64,
) -> Result<ColorPixels, Error> {
    let (mut page, orientation) = match (kind, number) {
        (Kind::Jpeg, 1) => formats::color_jpeg(bytes, settings)?,
        (Kind::Png, 1) => (formats::color_png(bytes, settings)?, 1),
        (Kind::Webp, 1) => webp::color(bytes, settings)?,
        (Kind::Plain, 1) => (plain_pixels::color_page(bytes, settings)?, 1),
        (Kind::Heif, _) => return Err(unsupported()),
        _ => return Err(failed("page number out of range")),
    };
    // Before it is turned, which takes its memory twice.
    shrink(&mut page, most);
    let (width, height, rgb) = orient_samples::<3>(page.width, page.height, page.rgb, orientation)?;
    Ok(ColorPixels {
        width,
        height,
        rgb,
        notes: page.notes,
    })
}

/// Averages squares of pixels, in place, until at most `most` are left.
fn shrink(page: &mut ColorPixels, most: u64) {
    let (w, h) = (page.width as usize, page.height as usize);
    let left = |step: usize| (w.div_ceil(step) as u64) * (h.div_ceil(step) as u64);
    let Some(step) = (1..=w.max(h)).find(|&step| left(step) <= most.max(1)) else {
        return;
    };
    if step == 1 {
        return;
    }
    let mut at = 0;
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let right = (x + step).min(w);
            let mut sum = [0u64; 3];
            let mut count = 0;
            for row in y..(y + step).min(h) {
                for p in page.rgb[(row * w + x) * 3..(row * w + right) * 3]
                    .as_chunks::<3>()
                    .0
                {
                    for (total, &v) in sum.iter_mut().zip(p) {
                        *total += u64::from(v);
                    }
                    count += 1;
                }
            }
            // Never past the pixels still to be read: `at` counts the squares before this one.
            for total in sum {
                page.rgb[at] = ((total + count / 2) / count) as u8;
                at += 1;
            }
        }
    }
    page.rgb.truncate(at);
    page.rgb.shrink_to_fit();
    page.width = w.div_ceil(step) as u32;
    page.height = h.div_ceil(step) as u32;
}

/// A presentation-only view. A format without a colour view retains its
/// honest single-channel fallback; recognition always uses `page`.
pub fn color_page(
    bytes: &[u8],
    number: usize,
    settings: Settings,
) -> Result<Option<ColorPixels>, Error> {
    match (kind(bytes)?, number) {
        (Kind::Tiff, 1..=MAX_PAGES) => {
            formats::tiff_rgb(&mut formats::tiff_sheet(bytes, number, settings)?)
        }
        (k, _) => static_color(k, bytes, number, settings, settings.max_pixels).map(Some),
    }
}

/// Draw the requested sheet in one pass, even when a TIFF has only the gray fallback.
///
/// A photo with more pixels than asked for, as every phone takes, is read whole up to the
/// ordinary ceiling and given smaller; a TIFF sheet is refused.
pub fn display_page(bytes: &[u8], number: usize, settings: Settings) -> Result<DisplayPage, Error> {
    match (kind(bytes)?, number) {
        (Kind::Tiff, 1..=MAX_PAGES) => {
            let mut sheet = formats::tiff_sheet(bytes, number, settings)?;
            if let Some(color) = formats::tiff_rgb(&mut sheet)? {
                Ok(DisplayPage::Color(color))
            } else {
                formats::tiff_gray(sheet).map(DisplayPage::Gray)
            }
        }
        (k, _) => {
            let whole = Settings {
                max_pixels: if plant("pictures-large-photo-refused") {
                    settings.max_pixels
                } else {
                    DEFAULT_MAX_PIXELS.max(settings.max_pixels)
                },
            };
            // What moves or has clear parts is never read for words, but shown all the same.
            if matches!((&k, number), (Kind::Webp, 1)) && webp::header(bytes).is_err() {
                return webp::display(bytes, whole, settings.max_pixels).map(DisplayPage::Color);
            }
            static_color(k, bytes, number, whole, settings.max_pixels).map(DisplayPage::Color)
        }
    }
}

fn area(width: u32, height: u32, settings: Settings) -> Result<usize, Error> {
    if width == 0 || height == 0 {
        return Err(failed("zero image dimension"));
    }
    let area = u64::from(width) * u64::from(height);
    if area > settings.max_pixels {
        return Err(Error::OverPixels);
    }
    usize::try_from(area).map_err(|_| failed("image exceeds addressable memory"))
}

fn buffer(len: usize) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| Error::Memory)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

fn gray(r: u8, g: u8, b: u8) -> u8 {
    // Pillow's fixed-point ITU-R 601-2 conversion, rounded to the nearest byte.
    ((u32::from(r) * 19595 + u32::from(g) * 38470 + u32::from(b) * 7471 + 32768) >> 16) as u8
}

fn orient(pixels: Pixels, orientation: u16) -> Result<Pixels, Error> {
    let (width, height, gray) =
        orient_samples::<1>(pixels.width, pixels.height, pixels.gray, orientation)?;
    Ok(Pixels {
        width,
        height,
        gray,
        notes: pixels.notes,
    })
}

fn orient_samples<const N: usize>(
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    orientation: u16,
) -> Result<(u32, u32, Vec<u8>), Error> {
    if !(1..=8).contains(&orientation) {
        return Err(failed("invalid image orientation"));
    }
    if orientation == 1 {
        return Ok((width, height, pixels));
    }
    let (w, h) = (width as usize, height as usize);
    let (width, height) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut turned = buffer(pixels.len())?;
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                8 => (y, w - 1 - x),
                _ => return Err(failed("invalid image orientation")),
            };
            let src = (y * w + x) * N;
            let dst = (dy * width + dx) * N;
            turned[dst..dst + N].copy_from_slice(&pixels[src..src + N]);
        }
    }
    Ok((width as u32, height as u32, turned))
}

fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}

#[cfg(test)]
mod display_color_tests {
    use super::*;
    #[test]
    fn lossless_rgb_tiff_retains_the_png_samples_but_other_layouts_keep_the_gray_page()
    -> Result<(), Error> {
        let settings = Settings::default();
        let same_png = color_page(include_bytes!("../tests/data/color.png"), 1, settings)?
            .ok_or_else(|| failed("missing reference RGB"))?;
        let src = include_bytes!("../tests/data/color.tiff");
        let DisplayPage::Color(actual) = display_page(src, 1, settings)? else {
            return Err(failed("missing TIFF RGB"));
        };
        assert_eq!(actual, same_png);
        assert_eq!(Some(actual), color_page(src, 1, settings)?);
        assert!(matches!(
            display_page(src, 1, Settings { max_pixels: 5 }),
            Err(Error::OverPixels)
        ));
        for src in [
            include_bytes!("../tests/data/alpha.tiff").as_slice(),
            include_bytes!("../tests/data/group3.tiff"),
            include_bytes!("../tests/data/gray16.tiff"),
            include_bytes!("../tests/data/palette.tiff"),
            include_bytes!("../tests/data/cmyk.tiff"),
        ] {
            let DisplayPage::Gray(gray) = display_page(src, 1, settings)? else {
                return Err(failed("expected gray TIFF"));
            };
            assert_eq!(gray, page(src, 1, settings)?);
            assert!(color_page(src, 1, settings)?.is_none());
        }
        Ok(())
    }

    #[test]
    fn png_and_turned_jpeg_keep_real_colors_and_the_ordinary_gray_path() -> Result<(), Error> {
        for (src, w, h, red, blue) in [
            (
                include_bytes!("../tests/data/color.png").as_slice(),
                2,
                3,
                0,
                2,
            ),
            (
                include_bytes!("../tests/data/turned.jpeg").as_slice(),
                3,
                2,
                2,
                1,
            ),
        ] {
            let img = color_page(src, 1, Settings::default())?
                .ok_or_else(|| failed("missing test color"))?;
            assert_eq!((img.width, img.height), (w, h));
            let (rgb, tail) = img.rgb.as_chunks::<3>();
            assert!(tail.is_empty());
            assert!(rgb[red][0] > 220 && rgb[red][1] < 25 && rgb[red][2] < 25);
            assert!(rgb[blue][2] > 220 && rgb[blue][0] < 25 && rgb[blue][1] < 25);
            let old = page(src, 1, Settings::default())?;
            assert_eq!(
                rgb.iter()
                    .map(|p| gray(p[0], p[1], p[2]))
                    .collect::<Vec<_>>(),
                old.gray
            );
            assert_eq!(
                color_page(src, 1, Settings { max_pixels: 5 }),
                Err(Error::OverPixels)
            );
        }
        Ok(())
    }

    #[test]
    fn a_photo_with_more_pixels_than_asked_for_is_shown_smaller_and_upright() -> Result<(), Error> {
        // Two by three as shown: red and blue lie in opposite corners (the test above).
        let src = include_bytes!("../tests/data/turned.jpeg");
        let DisplayPage::Color(small) = display_page(src, 1, Settings { max_pixels: 5 })? else {
            return Err(failed("expected colour"));
        };
        assert_eq!((small.width, small.height, small.rgb.len()), (2, 1, 6));
        // Past the ordinary ceiling nothing is decoded.
        let wide = include_bytes!("../tests/data/wide.png");
        assert!(matches!(
            display_page(wide, 1, Settings { max_pixels: 5 }),
            Err(Error::OverPixels)
        ));
        Ok(())
    }

    #[test]
    fn a_smaller_picture_averages_squares_also_at_its_edges() {
        let mut page = ColorPixels {
            width: 3,
            height: 3,
            rgb: [0, 10, 40, 20, 30, 60, 100, 200, 7]
                .iter()
                .flat_map(|&v| [v, 255 - v, 9])
                .collect(),
            notes: String::new(),
        };
        shrink(&mut page, 9);
        assert_eq!(
            (page.width, page.rgb.len()),
            (3, 27),
            "small enough already"
        );
        shrink(&mut page, 8);
        assert_eq!((page.width, page.height), (2, 2));
        let red: Vec<u8> = page.rgb.iter().copied().step_by(3).collect();
        assert_eq!(red, [15, 50, 150, 7]);
    }
}
