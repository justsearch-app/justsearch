//! An editor-saved image, not a reconstruction of Word or Writer pages.
use jsr_pictures::{ColorPixels, Error, Settings};
use std::time::{Duration, Instant};

pub(super) fn page(
    bytes: &[u8],
    number: usize,
    settings: Settings,
    ms: u64,
) -> Result<ColorPixels, Error> {
    let absent = || Error::Failed("no saved letter cover is available".into());
    if number != 1 {
        return Err(absent());
    }
    let deadline = Instant::now()
        .checked_add(Duration::from_millis(ms))
        .ok_or_else(absent)?;
    let png = jsr_office::odt::saved_cover(bytes, deadline)
        .map_err(|_| absent())?
        .ok_or_else(absent)?;
    let settings = Settings {
        max_pixels: settings.max_pixels.min(1024 * 1024),
    };
    jsr_pictures::color_page(&png, 1, settings)?.ok_or_else(absent)
}
