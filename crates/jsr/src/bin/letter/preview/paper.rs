//! How finely a page is drawn for its small picture.
use super::{LIMIT, PASSING, UNAVAILABLE, UNSEEN};
use crate::identity::Result;
use jsr_scans::drawing::{Page, Pixels};

/// A normal A4 page comes to about 1323 x 1872, more than any small picture has. A larger sheet is
/// drawn coarser until it fits.
const PAGE: u64 = 2_500_000;
const PHOTO: u64 = 4_000_000;
const WAIT: u64 = 3500;

const TIME: &str = "The picture of this page took too long.";

pub(super) fn page(pdf: bool, draw: impl FnOnce(u64, u64) -> Result<Page>) -> Result<Pixels> {
    let fine = pdf && !jsr_engine::plant("desktop-overdraws-scans");
    match draw(if fine { PAGE } else { PHOTO }, WAIT)? {
        Page::Pixels(p) => Ok(p),
        Page::OverPixels => Err(LIMIT.into()),
        Page::Timeout => Err(TIME.into()),
        // Only the reader's own word is about the file. One that ended says nothing of it.
        Page::Failed(why) if why == jsr_scans::film::NO_PICTURE => Err(UNSEEN.into()),
        Page::Failed(_) => Err(UNAVAILABLE.into()),
        Page::Died => Err(PASSING.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What the page came to, and how finely it was drawn.
    fn drawn(pdf: bool, answer: Result<Page>) -> (Result<Pixels>, u64) {
        let mut fine = 0;
        let page = page(pdf, |p, _| {
            fine = p;
            answer
        });
        (page, fine)
    }
    fn pixels() -> Page {
        Page::Pixels(Pixels {
            width: 3,
            height: 2,
            gray: vec![0, 20, 255, 255, 10, 255],
            notes: String::new(),
        })
    }
    #[test]
    fn a_page_is_drawn_no_finer_than_it_is_seen() {
        let (page, fine) = drawn(true, Ok(pixels()));
        assert!(page.is_ok());
        assert_eq!(fine, PAGE);
        assert_eq!(drawn(false, Ok(pixels())).1, PHOTO);
    }
    #[test]
    fn only_what_the_file_itself_is_the_reason_of_is_said_of_it() {
        let end = |answer| drawn(true, answer).0.unwrap_err();
        assert_eq!(end(Ok(Page::OverPixels)), LIMIT);
        assert_eq!(end(Ok(Page::Timeout)), TIME);
        assert_eq!(end(Err("source changed".into())), "source changed");
        // A reader that ended is no word about the file.
        assert_eq!(end(Ok(Page::Died)), PASSING);
        assert_eq!(end(Ok(Page::Failed("invalid source".into()))), UNAVAILABLE);
        assert_eq!(
            end(Ok(Page::Failed(jsr_scans::film::NO_PICTURE.into()))),
            UNSEEN
        );
    }
}
