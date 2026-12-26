//! Draw only the known visible photograph at its actual position on a slide.
//! Called inside the existing byte-limited, permission-bounded page helper.
use jsr_pictures::{Error, Pixels, Settings};
use std::{io::Cursor, time::Instant};

fn failed(reason: &'static str) -> Error {
    Error::Failed(reason.into())
}

// 144 pixels per inch (one pixel = 6,350 EMU); round using integers, not
// arbitrary picture dimensions. The stored boxes are in this same slide frame.
const EMU_PER_PIXEL: u64 = 6_350;
fn pixels(emu: u64) -> Result<u32, Error> {
    emu.div_ceil(EMU_PER_PIXEL)
        .try_into()
        .map_err(|_| Error::OverPixels)
}

pub fn page(
    bytes: &[u8],
    number: usize,
    max_pixels: u64,
    deadline: Instant,
) -> Result<Pixels, Error> {
    let limits = jsr_office::Limits {
        deadline: Some(deadline),
        ..Default::default()
    };
    let picture = jsr_office::slide_picture::read(Cursor::new(bytes), number, &limits)
        .map_err(|_| failed("could not read the slide picture within the document limits"))?
        .ok_or_else(|| failed("no supported visible picture on this slide"))?;
    let width = pixels(picture.slide.0)?;
    let height = pixels(picture.slide.1)?;
    let area = u64::from(width) * u64::from(height);
    if area == 0 || area > max_pixels {
        return Err(Error::OverPixels);
    }
    let (x0, y0) = (pixels(picture.origin.0)?, pixels(picture.origin.1)?);
    let extent = |a: u64, b: u64| a.checked_add(b).ok_or(Error::OverPixels).and_then(pixels);
    let (x1, y1) = (
        extent(picture.origin.0, picture.extent.0)?,
        extent(picture.origin.1, picture.extent.1)?,
    );
    if x0 >= x1 || y0 >= y1 || x1 > width || y1 > height {
        return Err(failed("picture outside the slide pixel grid"));
    }
    if picture.bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        // The ordinary monochrome picture reader deliberately ignores alpha.
        // On a composed slide that could publish hidden letters: decline such
        // pictures instead of extracting the pixels underneath transparency.
        let mut decoder = png::Decoder::new(Cursor::new(&picture.bytes));
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let reader = decoder
            .read_info()
            .map_err(|_| failed("unreadable PNG slide picture"))?;
        let info = reader.info();
        if matches!(
            info.color_type,
            png::ColorType::GrayscaleAlpha | png::ColorType::Rgba
        ) || info.trns.is_some()
            || info.animation_control.is_some()
        {
            return Err(failed("transparent or animated slide picture not read"));
        }
    } else if !picture.bytes.starts_with(b"\xff\xd8") {
        return Err(failed("unsupported slide picture"));
    }
    let image = jsr_pictures::page(&picture.bytes, 1, Settings { max_pixels })?;
    let area = usize::try_from(area).map_err(|_| Error::OverPixels)?;
    let mut gray = Vec::new();
    gray.try_reserve_exact(area).map_err(|_| Error::Memory)?;
    gray.resize(area, 255);
    let (dx, dy) = (u64::from(x1 - x0), u64::from(y1 - y0));
    for y in y0..y1 {
        if y % 128 == 0 && Instant::now() >= deadline {
            return Err(failed("slide picture time limit reached"));
        }
        let sy = u64::from(y - y0) * u64::from(image.height) / dy;
        let old = &image.gray[(sy * u64::from(image.width)) as usize..][..image.width as usize];
        let row =
            &mut gray[(u64::from(y) * u64::from(width) + u64::from(x0)) as usize..][..dx as usize];
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = old[((x as u64) * u64::from(image.width) / dx) as usize];
        }
    }
    Ok(Pixels {
        width,
        height,
        gray,
        notes: "Opaque visible slide picture in original slide coordinates.".into(),
    })
}
