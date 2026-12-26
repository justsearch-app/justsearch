//! A file shown page by page: each page as the window comes near it, and the words of all of them
//! to look for matches in.
use super::found::Found;
use super::read::{drawn, over, placed, slide_point, unsaid};
use super::why::{STOPPED, reason, unshown};
use super::wire::{Sizes, Text, fitting, page};
use super::{PICTURE, Stop, TEXT, Tries, Want, Work, limits, same};
use crate::{identity::Item, slide_wire::Slide};
use jsr_scans::drawing::{
    ASK_DRAW, ASK_SIZES, ASK_WORDS, DESCRIBED, Drawing, MAX_VIEW_PAGES, Viewed,
};
use serde_json::json;
use std::sync::Arc;

/// Where looking through the words of all pages has come to.
struct Seek {
    next: usize,
    left: usize,
    bytes: usize,
}

struct Pages<'a> {
    work: &'a Work,
    item: &'a Arc<Item>,
    verified: &'a Arc<Found>,
    draw: &'a mut Drawing,
    tries: Tries,
    /// How large each is shown, and how large it is in the file.
    sizes: Vec<(f64, f64)>,
    whole: Vec<(f64, f64)>,
    /// So many the file has; no more than `sizes` are shown.
    count: usize,
    /// Taken apart by the helper and built by the window.
    built: bool,
}

impl Work {
    pub(super) fn pages(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
        draw: &mut Drawing,
        mut tries: Tries,
        contents: &[u8; 32],
    ) -> std::result::Result<(), Stop> {
        let built = DESCRIBED.contains(&verified.kind.as_str());
        let answer = self.asked(draw, &mut tries, (ASK_SIZES, 0, 0), None);
        let sizes = match &answer {
            Ok(Viewed::Answer { notes, .. }) => serde_json::from_str::<Sizes>(notes).ok(),
            _ => None,
        };
        let Some(Sizes {
            pages: count,
            sizes: whole,
        }) = sizes
        else {
            if built {
                return self.words();
            }
            return Err(match answer? {
                Viewed::Answer { .. } => STOPPED,
                other => unshown(Some(&other), &verified.outcome),
            }
            .into());
        };
        // In pixels of the picture; shown no larger than a sheet of paper.
        let mut sizes = whole.clone();
        if verified.kind == "picture" {
            for (w, h) in &mut sizes {
                let shrink = (PICTURE / w.max(*h)).min(1.0);
                (*w, *h) = ((*w * shrink).max(1.0), (*h * shrink).max(1.0));
            }
        }
        let sound = |v: &f64| v.is_finite() && (1.0..=20_000.0).contains(v);
        if sizes.is_empty()
            || sizes.len() > MAX_VIEW_PAGES
            || !sizes.iter().all(|(w, h)| sound(w) && sound(h))
        {
            return Err(reason(&verified.outcome).into());
        }
        self.confirm(item, verified)?;
        self.tell(
            "opened",
            json!({"pages":count,"sizes":sizes,"limits":verified.limits,"same":same(contents)}),
        );
        let mut pages = Pages {
            work: self,
            item,
            verified,
            draw,
            tries,
            sizes,
            whole,
            count,
            built,
        };
        let mut seek: Option<Seek> = None;
        while let Some(want) = self.desk.next(|wishes| {
            if let Some(from) = wishes.seek.take() {
                seek = Some(Seek {
                    next: (from.max(1) as usize - 1).min(pages.sizes.len() - 1),
                    left: pages.sizes.len(),
                    bytes: 0,
                });
            }
            let want = wishes.page();
            (want.is_some() || seek.is_some()).then_some(want)
        }) {
            if let Some(want) = want {
                pages.show(want)?;
            } else if let Some(at) = &mut seek
                && pages.texts(at)?
            {
                seek = None;
            }
        }
        Ok(())
    }
}

impl Pages<'_> {
    fn show(&mut self, want: Want) -> std::result::Result<(), Stop> {
        let (work, verified) = (self.work, self.verified);
        let at = (want.page as usize).checked_sub(1);
        let Some((at, &(w, h))) = at.and_then(|n| Some((n, self.sizes.get(n)?))) else {
            return Ok(());
        };
        if want.again {
            self.tries = Tries::default();
        }
        let wide = fitting(want.width, w, h, limits(&verified.kind).1);
        let ask = (ASK_DRAW, want.page, wide);
        let answer = work.asked(self.draw, &mut self.tries, ask, Some(want.page))?;
        if answer == Viewed::Timeout && !work.desk.waits(Some(want.page)) {
            // Out of sight by now. The window asks for it when it is back.
            return Ok(());
        }
        let read = verified.read.get(&want.page);
        let shown = if self.built {
            let (tries, form) = (&mut self.tries, Slide::read);
            let mut slide = work.slide(self.draw, tries, want, answer, form, None)?;
            if let Some(lines) = read {
                slide["read"] = json!(placed(lines, Some(slide_point())));
            }
            slide
        } else {
            let mut shown = page(want, answer);
            if let (Some(lines), Some(width)) = (read, shown["width"].as_f64()) {
                let scale = if verified.kind == "picture" {
                    over(lines, self.whole[at], width)
                } else {
                    drawn(lines, (w, h), width)
                };
                shown["read"] = json!(placed(lines, scale));
            }
            shown
        };
        work.confirm(self.item, verified)?;
        work.tell("page", shown);
        Ok(())
    }

    /// The words of a few pages at a time, so that a page wanted meanwhile comes first. True once
    /// these were the last.
    fn texts(&mut self, at: &mut Seek) -> std::result::Result<bool, Stop> {
        let mut texts = Vec::new();
        for _ in 0..8 {
            if at.left == 0 || at.bytes > TEXT {
                break;
            }
            let number = at.next as u32 + 1;
            let ask = (ASK_WORDS, number, 0);
            let mut text = match self.work.asked(self.draw, &mut self.tries, ask, None)? {
                Viewed::Answer { notes, .. } => {
                    serde_json::from_str::<Text>(&notes).map_or(String::new(), |t| t.text)
                }
                _ => String::new(),
            };
            if let Some(lines) = self.verified.read.get(&number) {
                // Of a slide only the picture was read, not what is written beside it.
                let own = if self.built { "" } else { &text };
                let more = unsaid(own, lines);
                text.push_str(&more);
            }
            at.bytes += text.len();
            texts.push(json!([number, text]));
            at.next = (at.next + 1) % self.sizes.len();
            at.left -= 1;
        }
        let done = at.left == 0 || at.bytes > TEXT;
        let all = at.left == 0 && self.count == self.sizes.len();
        self.work.confirm(self.item, self.verified)?;
        self.work
            .tell("texts", json!({"texts":texts,"done":done,"all":all}));
        Ok(done)
    }
}
