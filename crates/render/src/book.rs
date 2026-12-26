//! One opened PDF, read page by page: the file's page list is read once, not again for each page.
use crate::{ColorPixels, Error, Settings, Word, failed, letters, load, paint_page, upright};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, Rect};

pub struct Book {
    pdf: Pdf,
}

impl Book {
    pub fn open(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self { pdf: load(bytes)? })
    }

    pub fn pages(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Width and height in points, as the page is shown.
    pub fn size(&self, number: usize) -> Result<(f64, f64), Error> {
        let (w, h, _) = upright(self.page(number)?)?;
        Ok((w, h))
    }

    fn page(&self, number: usize) -> Result<&hayro::hayro_syntax::page::Page<'_>, Error> {
        number
            .checked_sub(1)
            .and_then(|n| self.pdf.pages().get(n))
            .ok_or_else(|| failed("page number out of range"))
    }

    /// The page `width` pixels wide, and its words at their places in that picture.
    pub fn draw(
        &self,
        number: usize,
        width: u32,
        max_pixels: u64,
    ) -> Result<(ColorPixels, Vec<Word>), Error> {
        let page = self.page(number)?;
        let (w, _, _) = upright(page)?;
        let drawn = paint_page(
            page,
            Settings {
                dpi: f64::from(width) * 72.0 / w,
                max_pixels,
            },
            crate::LEAST_DPI,
        )?;
        let transform = drawn.transform;
        let picture = drawn.colors()?;
        let area = Rect::new(0.0, 0.0, picture.width.into(), picture.height.into());
        let mut words = letters::words(page, transform, area);
        letters::look(&mut words, &picture.rgb, picture.width, picture.height);
        Ok((picture, words))
    }

    /// The words of a page alone, to look for matches on pages nobody has scrolled to.
    pub fn words(&self, number: usize) -> Result<Vec<Word>, Error> {
        let page = self.page(number)?;
        let (w, h, matrix) = upright(page)?;
        let area = Rect::new(0.0, 0.0, w, h);
        Ok(letters::words(page, Affine::new(matrix), area))
    }
}
