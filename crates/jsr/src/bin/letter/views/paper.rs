//! A Word file as it looks on paper.
use super::beyond::Seen;
use super::found::Found;
use super::wire::{painted, told};
use super::{Stop, Tries, WIDEST, Work, same};
use crate::{identity::Item, paper_wire::Head};
use jsr_scans::drawing::{ASK_DRAW, ASK_PICTURE, ASK_SIZES, Drawing, Viewed};
use serde_json::json;
use std::sync::Arc;

/// The first sheet of a Word file can be laid out: with this many paragraphs (see `paperStart` in
/// view/paper.js), or as soon as its pictures are asked for.
pub(super) fn enough(paragraphs: usize, pictures: bool) -> bool {
    !jsr_engine::plant("desktop-small-picture-reads-on") && (pictures || paragraphs >= 500)
}

impl Work {
    /// A Word file as it looks on paper: how its sheets and letters look, then its text piece by
    /// piece, then what else the search knows of it, then its pictures as the window comes near
    /// them. Where the helper says what no sheet is made of, its words are shown.
    pub(super) fn paper(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
        draw: &mut Drawing,
    ) -> std::result::Result<(), Stop> {
        let mut answer = |ask, piece| told(draw, ask, piece);
        let about = answer(ASK_SIZES, 0).and_then(|notes| Head::read(&notes));
        let Some((head, mut check)) = about else {
            return self.words();
        };
        let mut seen = Seen::default();
        head.small().for_each(|blocks| seen.add(blocks));
        self.confirm(item, verified)?;
        self.tell(
            "opened",
            json!({"paper":head,"limits":verified.limits,"same":same(&verified.fingerprint)}),
        );
        let (mut told, mut first) = (0, false);
        for number in 1..=head.pieces {
            {
                let desk = self.desk.lock();
                if desk.closed {
                    return Ok(());
                }
                if self.part && enough(told, !desk.pages.is_empty()) {
                    first = true;
                    break;
                }
            }
            let piece = answer(ASK_DRAW, number as u32).and_then(|notes| check.piece(&notes));
            let Some(piece) = piece else {
                return self.words();
            };
            seen.add(&piece.blocks);
            told += piece.blocks.len();
            self.confirm(item, verified)?;
            self.tell("piece", json!(piece));
        }
        if !first && !check.whole() {
            return self.words();
        }
        let beside = match &verified.known {
            Some(known) if !head.cut && !self.part => seen.beside(known),
            _ => Vec::new(),
        };
        self.confirm(item, verified)?;
        self.tell("beside", json!({"lines":beside}));
        let mut tries = Tries::default();
        while let Some(want) = self.desk.page() {
            let width = want.width.clamp(8, WIDEST);
            let ask = (ASK_PICTURE, want.page, width);
            let picture = match self.asked(draw, &mut tries, ask, Some(want.page))? {
                Viewed::Answer {
                    width,
                    height,
                    rgb,
                    notes,
                } => painted(&rgb, (width, height), &notes),
                _ => None,
            };
            self.confirm(item, verified)?;
            self.tell(
                "picture",
                json!({"page":want.page,"asked":width,"picture":picture}),
            );
        }
        Ok(())
    }
}
