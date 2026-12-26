//! A video as one still picture.
use super::found::Found;
use super::turns::within;
use super::why::{STOPPED, unseen};
use super::wire::page;
use super::{LOAD, PICTURE, Stop, TURN, Work, begin, load};
use crate::{
    identity::Item,
    support::{MISSING, program},
};
use jsr_scans::drawing::{DisplayFrame, Page, Viewed};
use serde_json::json;
use std::sync::Arc;

impl Work {
    /// A video stands as one still picture: the moment that looks like the question, or else its
    /// first one. The system's program is asked once and never by two views at a time.
    pub(super) fn film(&self, item: &Arc<Item>, verified: Found) -> std::result::Result<(), Stop> {
        let exe = program(verified.mine.programs()).ok_or(MISSING)?;
        let verified = Arc::new(verified);
        let picture = {
            let closed = || self.desk.lock().closed;
            let Some(_turn) = self.short.wait(TURN, closed) else {
                return Err(STOPPED.into());
            };
            let (own, listed) = (verified.clone(), item.clone());
            let loaded = within(LOAD, move || {
                crate::preview::unwritten(&listed, &own.original)
                    .map_err(|_| Stop::Trouble("changed"))?;
                load(&own, &exe)
            });
            let mut draw = loaded.ok_or(Stop::Trouble("away"))??.with_display_color();
            begin(&mut draw)?;
            match draw.frame(u64::from(item.film_page(1))) {
                Ok(DisplayFrame {
                    page: Page::Pixels(pixels),
                    rgb: Some(rgb),
                    ..
                }) => (pixels.width as usize, pixels.height as usize, rgb),
                Ok(DisplayFrame {
                    page: Page::Failed(why),
                    ..
                }) => return Err(unseen(&why).into()),
                _ => return Err(STOPPED.into()),
            }
        };
        self.confirm(item, &verified)?;
        let (w, h, rgb) = picture;
        let shrink = (PICTURE / w.max(h) as f64).min(1.0);
        let size = [w, h].map(|side| (side as f64 * shrink).max(1.0));
        self.tell("opened", json!({"pages":1,"sizes":[size],"limits":null}));
        loop {
            let wish = self.desk.next(|wishes| match wishes.seek.take() {
                Some(_) => Some(None),
                None => wishes.page().map(Some),
            });
            let Some(want) = wish else { return Ok(()) };
            let Some(want) = want else {
                self.tell("texts", json!({"texts":[],"done":true,"all":true}));
                continue;
            };
            if want.page != 1 {
                continue;
            }
            let step = (w / want.width.max(1) as usize).max(1);
            let shown = Viewed::Answer {
                width: w.div_ceil(step) as u32,
                height: h.div_ceil(step) as u32,
                rgb: jsr_pictures::reduce::<3>(&rgb, w, h, step),
                notes: r#"{"words":[]}"#.into(),
            };
            self.confirm(item, &verified)?;
            self.tell("page", page(want, shown));
        }
    }
}
