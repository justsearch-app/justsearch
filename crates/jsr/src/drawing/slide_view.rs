//! The slides of one presentation for as long as its view is open: what each one shows, and the
//! pictures in it. No outline, colour or letter is drawn here.
use super::picture_view::why;
use super::view::{Answer, Pages, failed, kept, soon, told, unknown};
use jsr_office::shapes::said;
use jsr_office::slides::Deck;
use jsr_pictures::Settings;
use jsr_render::Error;
use jsr_scans::drawing::{ASK_DRAW, ASK_PICTURE, ASK_SIZES, ASK_WORDS, MAX_VIEW_PAGES};
use serde_json::json;
use std::cell::RefCell;

pub(super) struct Slides {
    deck: RefCell<Deck>,
    ms: u64,
}

impl Slides {
    pub(super) fn open(bytes: &[u8], ms: u64) -> Result<Self, Error> {
        let (bytes, limits) = kept(bytes, ms)?;
        Ok(Self {
            deck: RefCell::new(Deck::open(bytes, limits).map_err(failed)?),
            ms,
        })
    }
}

impl Pages for Slides {
    fn answer(&self, ask: u8, page: usize, width: u32, most: u64) -> Result<Answer, Error> {
        let mut deck = self.deck.borrow_mut();
        let until = soon(self.ms);
        match ask {
            ASK_SIZES => {
                let sizes = vec![deck.size(); deck.slides().min(MAX_VIEW_PAGES)];
                Ok(told(json!({"pages": deck.slides(), "sizes": sizes})))
            }
            ASK_DRAW => deck.slide(page, until).map(told).map_err(failed),
            ASK_WORDS => {
                let slide = deck.slide(page, until).map_err(failed)?;
                Ok(told(json!({"text": said(&slide)})))
            }
            ASK_PICTURE => picture(&deck.picture(page, until).map_err(failed)?, width, most),
            _ => Err(unknown()),
        }
    }
}

/// A picture no smaller than asked for. Its colours come first; where parts of it are clear, how
/// much of each point is there follows in further rows.
pub(super) fn picture(bytes: &[u8], width: u32, most: u64) -> Result<Answer, Error> {
    let shown = jsr_pictures::shown(bytes, Settings::default()).map_err(why)?;
    let (w, h) = (shown.width as usize, shown.height as usize);
    let mut step = (w / width.max(1) as usize).max(1);
    // The cover of all points takes a third of the room of their colours.
    while (w.div_ceil(step) * h.div_ceil(step)) as u64 > most * 3 / 4 {
        step += 1;
    }
    let small = jsr_pictures::reduce::<4>(&shown.rgba, w, h, step);
    let (wide, high) = (w.div_ceil(step), h.div_ceil(step));
    let points = small.as_chunks::<4>().0;
    let mut rgb: Vec<u8> = points.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let clear = points.iter().any(|p| p[3] < 255);
    let mut rows = high;
    if clear {
        rgb.extend(points.iter().map(|p| p[3]));
        rows += high.div_ceil(3);
        rgb.resize(wide * rows * 3, 0);
    }
    let about = json!({"high": high, "clear": clear, "size": [shown.width, shown.height]});
    Ok(((wide as u32, rows as u32), rgb, about))
}
