//! What is shown as a text: from the file itself, or from its saved words with the pictures beside them.
use super::beyond::{beyond, standing};
use super::found::{Found, Known};
use super::turns::within;
use super::why::{STOPPED, reason, unread, unshown};
use super::wire::{Pieces, Shown, told};
use super::{LOAD, MAX_PIECES, RESTARTS, Stop, TURN, Want, Work, begin, bounds, load};
use crate::{identity::Item, support::program};
use jsr_office::form;
use jsr_scans::drawing::{
    ASK_FORM, ASK_SIZES, DisplayFrame, Drawing, GATHERED, Gathered, LAID, Page, Viewed,
};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc};

/// All of a text from a helper that was started for it, and whether it was cut.
fn whole(draw: &mut Drawing) -> Option<(Vec<Vec<Shown>>, bool)> {
    let mut answer = |ask, piece| told(draw, ask, piece);
    let pieces: Pieces = serde_json::from_str(&answer(ASK_SIZES, 0)?).ok()?;
    if pieces.pieces == 0 || pieces.pieces > MAX_PIECES {
        return None;
    }
    let blocks = (1..=pieces.pieces).map(|n| serde_json::from_str(&answer(ASK_FORM, n)?).ok());
    Some((blocks.collect::<Option<_>>()?, pieces.cut))
}

fn told_as(pieces: &[Vec<Shown>]) -> Vec<Value> {
    pieces.iter().map(|p| json!(p)).collect()
}

fn opened(draw: &mut Drawing) -> Option<(Vec<Value>, bool)> {
    begin(draw).ok()?;
    let (pieces, cut) = whole(draw)?;
    Some((told_as(&pieces), cut))
}

fn laid(draw: &mut Drawing, known: &Known) -> Option<(Vec<Value>, bool)> {
    let (pieces, cut) = whole(draw)?;
    let mut shown = HashSet::new();
    pieces.iter().for_each(|p| standing(p, &mut shown));
    let mut all = told_as(&pieces);
    if !cut {
        let [mut above, below] = beyond(known, &shown);
        above.append(&mut all);
        above.extend(below);
        all = above;
    }
    Some((all, cut))
}

impl Work {
    /// The next picture still wanted, unless the view was closed.
    pub(super) fn wished(&self) -> Option<Want> {
        self.desk.lock().page()
    }

    /// Pictures beside a saved text, as the window comes near them. Between two requests no
    /// helper is kept. Where there is no picture, or none that can be shown, the text says it all.
    pub(super) fn beside(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
    ) -> std::result::Result<(), Stop> {
        let Some(exe) = program(verified.mine.programs()) else {
            return Ok(());
        };
        let mut restarts = 0;
        while self.desk.wanted() {
            let Some(_turn) = self.short.wait(TURN, || self.desk.lock().closed) else {
                continue;
            };
            let (verified_, exe) = (verified.clone(), exe.clone());
            let loaded = within(LOAD, move || load(&verified_, &exe));
            let Some(draw) = loaded.and_then(std::result::Result::ok) else {
                return Ok(());
            };
            // The saved cover comes in its colours; a photo on a slide in the checked greys.
            let mut draw = if verified.pictures == Some("cover") {
                draw.with_display_color()
            } else {
                draw
            };
            match begin(&mut draw) {
                Ok(()) => {}
                Err(Stop::Trouble(why)) => return Err(Stop::Trouble(why)),
                Err(Stop::Failed(..)) => return Ok(()),
            }
            while let Some(want) = self.wished() {
                let answer = draw.frame(u64::from(want.page));
                self.confirm(item, verified)?;
                let (picture, lost) = match answer {
                    Ok(DisplayFrame {
                        page: Page::Pixels(pixels),
                        rgb,
                        ..
                    }) => (crate::preview::scale(pixels, rgb).ok(), false),
                    Ok(DisplayFrame {
                        page: Page::OverPixels | Page::Failed(_),
                        ..
                    }) => (None, false),
                    _ => (None, true),
                };
                self.tell("picture", json!({"page":want.page,"image":picture}));
                if lost {
                    restarts += 1;
                    if restarts > RESTARTS {
                        return Ok(());
                    }
                    break;
                }
            }
        }
        Ok(())
    }

    /// A text comes as a whole, piece after piece; then its helper has nothing left to do.
    pub(super) fn text(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
        draw: &mut Drawing,
    ) -> std::result::Result<(), Stop> {
        let mut answer = |ask, piece| match draw.view(ask, piece, 0) {
            Ok(Viewed::Answer { notes, .. }) => Ok(notes),
            other => Err(Stop::from(unshown(other.ok().as_ref(), &verified.outcome))),
        };
        // Of a long one the part around the line that was found.
        let line = self.line.map_or(0, |l| u32::try_from(l).unwrap_or(0));
        let pieces: Pieces =
            serde_json::from_str(&answer(ASK_SIZES, line)?).map_err(|_| Stop::from(STOPPED))?;
        if pieces.pieces > MAX_PIECES {
            return Err(STOPPED.into());
        }
        self.confirm(item, verified)?;
        self.tell(
            "opened",
            json!({"text":verified.kind,"pieces":pieces.pieces,"cut":pieces.cut,"limits":verified.limits}),
        );
        for piece in 1..=pieces.pieces {
            if self.desk.lock().closed {
                return Ok(());
            }
            let blocks: Vec<Shown> =
                serde_json::from_str(&answer(ASK_FORM, piece)?).map_err(|_| Stop::from(STOPPED))?;
            self.confirm(item, verified)?;
            self.tell("form", json!({"piece":piece,"blocks":blocks}));
        }
        Ok(())
    }

    /// The files inside an archive, laid out by the helper. Nothing when it can't: then the saved
    /// text is shown as it is.
    pub(super) fn inside(&self, verified: &Found, inside: &Gathered) -> Option<(Vec<Value>, bool)> {
        let _turn = self.short.wait(TURN, || self.desk.lock().closed)?;
        let command = [
            program(verified.mine.programs())?.into_os_string(),
            "helper".into(),
        ];
        let mut draw =
            Drawing::gathered(serde_json::to_vec(inside).ok()?, &command, bounds(GATHERED)).ok()?;
        opened(&mut draw)
    }

    /// A calendar, contacts or a notebook, laid out by the helper from the file itself. Nothing when
    /// it can't: then the saved text is shown as it is.
    pub(super) fn laid(&self, verified: &Found) -> Option<(Vec<Value>, bool)> {
        if self.plain || self.words || !LAID.contains(&verified.kind.as_str()) {
            return None;
        }
        let _turn = self.short.wait(TURN, || self.desk.lock().closed)?;
        let mut draw = load(verified, &program(verified.mine.programs())?)
            .ok()?
            .with_whole_view();
        opened(&mut draw)
    }

    /// A Word file: its body as it was laid out, then whatever else the search knows of it. One
    /// that cannot be taken apart shows its saved text.
    pub(super) fn word(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
        draw: &mut Drawing,
        known: &Known,
    ) -> std::result::Result<(), Stop> {
        let own = laid(draw, known);
        if own.is_none() && unread(&known.form, &verified.outcome) {
            return Err(reason(&verified.outcome).into());
        }
        let text = own.unwrap_or_else(|| form::pieces(known.form.clone()));
        self.confirm(item, verified)?;
        let limits = json!({"limits":verified.limits});
        self.opened(&verified.kind, text, None, limits);
        Ok(())
    }
}
