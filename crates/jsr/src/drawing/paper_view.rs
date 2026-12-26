//! One Word file for as long as its view is open: its text in pieces, with the look of all of it,
//! and the pictures in it. Where its pages end is decided by the window, which has the fonts.
use super::slide_view::picture;
use super::view::{Answer, Pages, failed, kept, soon, told, unknown};
use jsr_office::paper::Paper;
use jsr_render::Error;
use jsr_scans::drawing::{ASK_DRAW, ASK_PICTURE, ASK_SIZES};
use std::cell::RefCell;

pub(super) struct Sheets {
    paper: RefCell<Paper>,
    ms: u64,
}

impl Sheets {
    pub(super) fn open(bytes: &[u8], ms: u64) -> Result<Self, Error> {
        let (bytes, limits) = kept(bytes, ms)?;
        Ok(Self {
            paper: RefCell::new(Paper::open(bytes, limits).map_err(failed)?),
            ms,
        })
    }
}

impl Pages for Sheets {
    fn answer(&self, ask: u8, page: usize, width: u32, most: u64) -> Result<Answer, Error> {
        let mut paper = self.paper.borrow_mut();
        match ask {
            ASK_SIZES => Ok(told(paper.head().clone())),
            ASK_DRAW => {
                let piece = paper.piece(page).cloned();
                piece.map(told).ok_or_else(|| failed("no such piece"))
            }
            ASK_PICTURE => {
                let bytes = paper.picture(page, soon(self.ms)).map_err(failed)?;
                picture(&bytes, width, most)
            }
            _ => Err(unknown()),
        }
    }
}
