//! One picture, or the pages of a scan kept as a picture, for as long as its view is open.
use super::view::{self, Answer, Pages};
use jsr_pictures::{DisplayPage, Settings};
use jsr_render::Error;
use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, ASK_WORDS, MAX_VIEW_PAGES};
use serde_json::json;
use std::cell::RefCell;

pub(super) struct Pictures {
    bytes: Vec<u8>,
    sizes: Vec<(u32, u32)>,
    /// The page drawn last, whole: a larger one of the same is asked for next.
    last: RefCell<Option<(usize, Sheet)>>,
}
struct Sheet {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

pub(super) fn why(error: jsr_pictures::Error) -> Error {
    match error {
        jsr_pictures::Error::Memory => Error::Memory,
        jsr_pictures::Error::OverPixels => Error::OverPixels,
        jsr_pictures::Error::Failed(why) => Error::Failed(why),
    }
}

impl Pictures {
    pub(super) fn open(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self {
            sizes: jsr_pictures::sizes(bytes).map_err(why)?,
            bytes: bytes.to_vec(),
            last: RefCell::new(None),
        })
    }
    fn sheet(&self, page: usize) -> Result<Sheet, Error> {
        // The answer is bounded by the caller; what is decoded for it, by the readers' own limit.
        let drawn = jsr_pictures::display_page(&self.bytes, page, Settings::default());
        let (width, height, rgb) = match drawn.map_err(why)? {
            DisplayPage::Color(p) => (p.width, p.height, p.rgb),
            DisplayPage::Gray(p) => {
                let mut rgb = Vec::new();
                rgb.try_reserve_exact(p.gray.len() * 3)
                    .map_err(|_| Error::Memory)?;
                rgb.extend(p.gray.iter().flat_map(|v| [*v; 3]));
                (p.width, p.height, rgb)
            }
        };
        Ok(Sheet {
            width: width as usize,
            height: height as usize,
            rgb,
        })
    }
}

impl Pages for Pictures {
    fn answer(&self, ask: u8, page: usize, width: u32, most: u64) -> Result<Answer, Error> {
        match ask {
            ASK_SIZES => {
                let shown = &self.sizes[..self.sizes.len().min(MAX_VIEW_PAGES)];
                let sizes = json!({"pages": self.sizes.len(), "sizes": shown});
                Ok(view::told(sizes))
            }
            ASK_DRAW => {
                let mut last = self.last.borrow_mut();
                if last.as_ref().is_none_or(|(n, _)| *n != page) {
                    *last = None;
                    *last = Some((page, self.sheet(page)?));
                }
                let Some((_, sheet)) = &*last else {
                    return Err(Error::Failed("no picture".into()));
                };
                let (w, h) = (sheet.width, sheet.height);
                // No smaller than asked for, unless that is more than the caller takes.
                let mut step = (w / width.max(1) as usize).max(1);
                while (w.div_ceil(step) * h.div_ceil(step)) as u64 > most {
                    step += 1;
                }
                let rgb = jsr_pictures::reduce::<3>(&sheet.rgb, w, h, step);
                let size = (w.div_ceil(step) as u32, h.div_ceil(step) as u32);
                Ok((size, rgb, json!({"words": []})))
            }
            ASK_WORDS => Ok(view::told(json!({"text": ""}))),
            _ => Err(view::unknown()),
        }
    }
}
