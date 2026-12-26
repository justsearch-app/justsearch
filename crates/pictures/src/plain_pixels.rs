//! Uncompressed 8-bit pixels (binary PGM and PPM), as the system's picture program hands over
//! a HEIC photo. No page is listed for a file of this kind: `page_count` refuses it.
use crate::{ColorPixels, Error, Pixels, Settings, area, buffer, failed, gray};

struct Plain<'a> {
    width: u32,
    height: u32,
    channels: usize,
    samples: &'a [u8],
}

/// `P5` or `P6`, width, height and 255, each ended by one white-space byte, then the samples.
fn read(bytes: &[u8], settings: Settings) -> Result<Plain<'_>, Error> {
    let broken = || failed("invalid plain pixels");
    let mut rest = bytes;
    let mut field = || {
        // The longest number here, a width, has ten digits.
        let end = rest.iter().take(11).position(u8::is_ascii_whitespace)?;
        let word = std::str::from_utf8(&rest[..end]).ok()?;
        rest = &rest[end + 1..];
        Some(word)
    };
    let channels = match field() {
        Some("P5") => 1,
        Some("P6") => 3,
        _ => return Err(broken()),
    };
    let mut number = || field()?.parse::<u32>().ok();
    let (width, height, most) = (number(), number(), number());
    let (Some(width), Some(height), Some(255)) = (width, height, most) else {
        return Err(broken());
    };
    let size = area(width, height, settings)?.checked_mul(channels);
    if size != Some(rest.len()) {
        return Err(broken());
    }
    Ok(Plain {
        width,
        height,
        channels,
        samples: rest,
    })
}

/// Its size, from the head alone.
pub(crate) fn dimensions(bytes: &[u8]) -> Result<(u32, u32), Error> {
    read(bytes, Settings::default()).map(|plain| (plain.width, plain.height))
}

pub(crate) fn page(bytes: &[u8], settings: Settings) -> Result<Pixels, Error> {
    let plain = read(bytes, settings)?;
    let mut pixels = buffer(plain.samples.len() / plain.channels)?;
    if plain.channels == 1 {
        pixels.copy_from_slice(plain.samples);
    } else {
        for (out, rgb) in pixels.iter_mut().zip(plain.samples.as_chunks::<3>().0) {
            *out = gray(rgb[0], rgb[1], rgb[2]);
        }
    }
    Ok(Pixels {
        width: plain.width,
        height: plain.height,
        gray: pixels,
        notes: String::new(),
    })
}

pub(crate) fn color_page(bytes: &[u8], settings: Settings) -> Result<ColorPixels, Error> {
    let plain = read(bytes, settings)?;
    let each = 3 / plain.channels;
    let mut rgb = buffer(plain.samples.len() * each)?;
    for (out, sample) in rgb.chunks_exact_mut(each).zip(plain.samples) {
        out.fill(*sample);
    }
    Ok(ColorPixels {
        width: plain.width,
        height: plain.height,
        rgb,
        notes: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_pixels_are_exact_and_bounded() -> Result<(), Error> {
        let all = Settings::default();
        let color = b"P6\n2 1\n255\n\xff\0\0\0\0\xff";
        let page_ = crate::page(color, 1, all)?;
        assert_eq!(
            (page_.width, page_.height, page_.gray),
            (2, 1, vec![76, 29])
        );
        let shown = crate::color_page(color, 1, all)?.ok_or_else(|| failed("no color"))?;
        assert_eq!(shown.rgb, color[11..]);
        let grey = b"P5\n1 2\n255\n\x07\xf0";
        assert_eq!(crate::page(grey, 1, all)?.gray, [7, 240]);
        assert_eq!(color_page(grey, all)?.rgb, [7, 7, 7, 240, 240, 240]);
        assert!(crate::page_count(color).is_err());
        let small = Settings { max_pixels: 1 };
        assert_eq!(crate::page(color, 1, small), Err(Error::OverPixels));
        for bad in [
            &b"P6\n2 1\n255\n\xff\0\0\0\0"[..],
            b"P6\n2 1\n255\n\xff\0\0\0\0\xff\0",
            b"P5\n2 1\n65535\n\0\0\0\0",
            b"P5\n0 1\n255\n",
            b"P5\n99999999999 1\n255\n",
            b"P5\n-1 1\n255\n",
            b"P5\n",
            b"P6",
        ] {
            assert!(crate::page(bad, 1, all).is_err(), "{bad:?}");
            assert!(crate::color_page(bad, 1, all).is_err(), "{bad:?}");
        }
        Ok(())
    }
}
