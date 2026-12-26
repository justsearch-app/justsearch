//! A workbook or a list as it looks.
use super::found::Found;
use super::wire::told;
use super::{ON_CELLS, Sent, Stop, Tries, Work};
use crate::{identity::Item, sheet_wire, slide_wire::Slide};
use jsr_scans::drawing::{ASK_DRAW, ASK_FORM, ASK_SIZES, ASK_WORDS, Drawing};
use serde_json::json;
use std::{sync::Arc, time::Instant};

impl Work {
    /// A workbook as it looks: its sheets first, then their cells part by part. Where the helper
    /// says what no sheet is made of, its words are shown.
    pub(super) fn sheets(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
        draw: &mut Drawing,
    ) -> std::result::Result<(), Stop> {
        let mut answer = |ask, piece| told(draw, ask, piece);
        // Of a long list the part around the line that was found.
        let line = self.line.map_or(0, |l| u32::try_from(l).unwrap_or(0));
        let about = answer(ASK_SIZES, line).and_then(|notes| sheet_wire::workbook(&notes));
        let Some((book, mut check)) = about else {
            return self.words();
        };
        let mut seen = book.names();
        let opened = || {
            self.confirm(item, verified)?;
            let limits = &verified.limits;
            self.tell(
                "opened",
                json!({"book":book,"cut":book.cut,"limits":limits}),
            );
            Ok::<_, Stop>(())
        };
        if book.pieces == 0 {
            opened()?;
        }
        for piece in 1..=book.pieces {
            if self.desk.lock().closed {
                return Ok(());
            }
            let Some(rows) = answer(ASK_FORM, piece).and_then(|notes| check.piece(&notes)) else {
                return self.words();
            };
            sheet_wire::shown(&rows, &mut seen);
            if piece == 1 {
                opened()?;
            }
            self.tell("sheet", json!({"rows":rows}));
        }
        let text = verified.words.as_deref().filter(|_| !book.cut);
        let mut beside = sheet_wire::Beside::new(text, &seen);
        let (things, mut tries) = (book.things(), Tries::default());
        // What a text box says stands on it, and not beside the cells once more.
        let (mut on, until) = (Vec::new(), Instant::now() + ON_CELLS);
        for number in 1..=things as u32 {
            if !beside.more() || Instant::now() > until || self.desk.lock().closed {
                break;
            }
            let said = answer(ASK_WORDS, number);
            if let Some(text) = said.and_then(|n| beside.lying(&n)) {
                on.push(json!([number, text]));
            }
        }
        self.tell("beside", json!({"lines":beside.lines,"on":on}));
        // What lies on the cells, as the window comes near it.
        if things == 0 {
            return Ok(());
        }
        let mut sent = Sent::default();
        while let Some(want) = self.desk.page() {
            if !(1..=things).contains(&(want.page as usize)) {
                continue;
            }
            let answer = self.asked(draw, &mut tries, (ASK_DRAW, want.page, 0), Some(want.page))?;
            let read = Slide::on_sheet;
            let thing = self.slide(draw, &mut tries, want, answer, read, Some(&mut sent))?;
            self.confirm(item, verified)?;
            self.tell("thing", thing);
        }
        Ok(())
    }
}
