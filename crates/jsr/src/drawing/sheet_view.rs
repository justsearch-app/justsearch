//! A workbook or a list for as long as its view is open: taken apart once and handed over in parts.
//! Only the numbers, colours and words of `jsr_office::sheet` ever leave this process.
use super::slide_view::picture;
use super::view::{Answer, Pages, failed, soon, told, unknown};
use jsr_office::shapes::said;
use jsr_office::sheet::{self, Told};
use jsr_render::Error;
use jsr_scans::drawing::{ASK_DRAW, ASK_FORM, ASK_PICTURE, ASK_SIZES, ASK_WORDS};
use serde_json::json;
use std::cell::RefCell;

pub(super) struct Cells {
    told: RefCell<Told>,
    ms: u64,
}

impl Cells {
    pub(super) fn open(bytes: &[u8], ms: u64) -> Result<Self, Error> {
        let limits = jsr_office::Limits {
            max_input_bytes: bytes.len() as u64,
            ..Default::default()
        };
        let told = sheet::read(bytes, &limits, soon(ms)).map_err(failed)?;
        Ok(Self::new(told, ms))
    }
    /// Of a long list the part around the line that was found.
    pub(super) fn list(bytes: &[u8], line: Option<u32>, ms: u64) -> Result<Self, Error> {
        let text = jsr_extract::decode_text(bytes).ok_or_else(|| failed("no text"))?;
        Ok(Self::new(sheet::list(&text, line, soon(ms)), ms))
    }
    fn new(told: Told, ms: u64) -> Self {
        let told = RefCell::new(told);
        Self { told, ms }
    }
}

impl Pages for Cells {
    fn answer(&self, ask: u8, number: usize, width: u32, most: u64) -> Result<Answer, Error> {
        let mut own = self.told.borrow_mut();
        let until = soon(self.ms);
        match ask {
            ASK_SIZES => Ok(told(own.about.clone())),
            ASK_DRAW => own.thing(number, until).map(told).map_err(failed),
            ASK_WORDS => {
                let thing = own.thing(number, until).map_err(failed)?;
                Ok(told(json!({"text": said(&thing)})))
            }
            ASK_PICTURE => picture(&own.picture(number, until).map_err(failed)?, width, most),
            _ => Err(unknown()),
        }
    }
    /// Its cells. Each part is asked for once.
    fn written(&self, ask: u8, number: usize) -> Option<String> {
        let mut own = self.told.borrow_mut();
        let part = own.pieces.get_mut(number.checked_sub(1)?);
        part.filter(|_| ask == ASK_FORM).map(std::mem::take)
    }
}
