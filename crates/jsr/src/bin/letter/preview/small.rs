//! The small picture of one result: an image in the line above the rows, or the page beside a
//! name. It is reduced from the same checked page the reader draws, never kept on disk.
use super::{UNAVAILABLE, reduce, reduced};
use crate::identity::Result;
use jsr_scans::drawing::Pixels;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Tile,
    Thumb,
    /// Opened under its row: a photo, or the first page of a file found by its name.
    Part,
}

impl Size {
    /// Twice what it takes on the screen, for dense displays.
    fn least(self) -> (usize, usize) {
        match self {
            Self::Tile => (420, 300),
            Self::Thumb => (316, 224),
            Self::Part => (1000, 680),
        }
    }
}

/// Beside a name a page is seen this much less high than wide; the rest is cut off below.
/// look/covers.js shows the first sheet of a Word file by the same rule and numbers.
const SEEN: f32 = 112.0 / 158.0;
/// An empty margin around what is written, and the narrowest piece shown, in parts of the width.
const MARGIN: f32 = 0.04;
const NARROWEST: f32 = 0.4;

/// Where something stands on a page whose upper part is almost empty: left, top, width, height.
/// None where the page seen from its top already shows it.
fn written(gray: &[u8], w: usize, h: usize) -> Option<[usize; 4]> {
    let step = w.div_ceil(120);
    let (across, down) = (w.div_ceil(step), h.div_ceil(step));
    let cells = reduce::<1>(gray, w, h, step);
    let mut sorted = cells.clone();
    let paper = *sorted.select_nth_unstable(cells.len() / 2).1;
    // The edge of a scan and a single speck are nothing written.
    let edge = across.div_ceil(50);
    let dark = |x: usize, y: usize| {
        (edge..across.saturating_sub(edge)).contains(&x)
            && (edge..down.saturating_sub(edge)).contains(&y)
            && cells[y * across + x].abs_diff(paper) > 12
    };
    let ink = |x: usize, y: usize| dark(x, y) && (dark(x + 1, y) || x > 0 && dark(x - 1, y));
    let rows: Vec<usize> = (0..down)
        .map(|y| (0..across).filter(|x| ink(*x, y)).count())
        .collect();
    let part = |width: usize, share: f32| ((width as f32 * share).round() as usize).max(1);
    let seen = part(across, SEEN).min(down);
    let within = |top: usize| top..(top + seen).min(down);
    // From side to side and from top to bottom.
    let bounds = |top: usize| {
        let lines = within(top).filter(|y| rows[*y] > 0);
        let (first, last) = (lines.clone().next()?, lines.clone().next_back()?);
        let on = |x: &usize| within(top).any(|y| ink(*x, y));
        let (left, right) = ((0..across).find(on)?, (0..across).rev().find(on)?);
        Some([left, first, right - left + 1, last - first + 1])
    };
    if bounds(0).is_some_and(|[_, _, wide, high]| wide * 2 >= across && high * 5 >= seen * 2) {
        return None;
    }
    // From the first line, unless little follows it, such as a page number above an empty half.
    let much = |top: usize| rows[within(top)].iter().sum::<usize>();
    let most = (0..down).map(much).max()?;
    let top = (0..down).find(|y| rows[*y] > 0 && much(*y) * 3 >= most)?;
    let [left, _, wide, _] = bounds(top)?;
    let margin = part(across, MARGIN);
    let width = (wide + 2 * margin).clamp(part(across, NARROWEST), across);
    let left = (left + wide / 2)
        .saturating_sub(width / 2)
        .min(across - width);
    let top = top
        .saturating_sub(margin)
        .min(down - part(width, SEEN).min(down));
    if width == across && top == 0 {
        return None;
    }
    // Enough below for a narrow window, where its place is higher than wide.
    let high = part(width, 1.3).min(down - top);
    let (x, y) = (left * step, top * step);
    Some([x, y, (width * step).min(w - x), (high * step).min(h - y)])
}

fn piece<const N: usize>(src: &[u8], w: usize, [x, y, wide, high]: [usize; 4]) -> Vec<u8> {
    src.chunks_exact(w * N)
        .skip(y)
        .take(high)
        .flat_map(|row| &row[x * N..(x + wide) * N])
        .copied()
        .collect()
}

/// The whole page or photo, no smaller than its place needs: the window cuts what is too much.
/// Of an almost empty page beside a name only the part with something on it, and `cut` says which.
pub(super) fn picture(
    mut page: Pixels,
    mut rgb: Option<Vec<u8>>,
    size: Size,
    paper: bool,
) -> Result<Value> {
    let (mut w, mut h) = (page.width as usize, page.height as usize);
    if w == 0 || h == 0 || w.checked_mul(h) != Some(page.gray.len()) {
        return Err(UNAVAILABLE.into());
    }
    let mut cut = None;
    if paper
        && matches!(size, Size::Thumb)
        && rgb.as_ref().is_none_or(|rgb| rgb.len() == w * h * 3)
        && let Some(part) = written(&page.gray, w, h)
    {
        page.gray = piece::<1>(&page.gray, w, part);
        rgb = rgb.map(|rgb| piece::<3>(&rgb, w, part));
        let share = |n: usize, of: usize| n as f64 / of as f64;
        cut = Some(
            json!({"x": share(part[0], w), "y": share(part[1], h), "w": share(part[2], w), "h": share(part[3], h)}),
        );
        [_, _, w, h] = part;
    }
    let (least_w, least_h) = size.least();
    // A very long strip of paper would stay large in the other direction.
    let step = (w / least_w)
        .min(h / least_h)
        .max(w.div_ceil(least_w * 4))
        .max(h.div_ceil(least_h * 4));
    let mut made = reduced(&page.gray, rgb.as_deref(), [w, h], step)?;
    made["cut"] = json!(cut);
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sized(width: u32, height: u32, size: Size) -> (u64, u64) {
        let page = Pixels {
            width,
            height,
            gray: vec![200; (width * height) as usize],
            notes: String::new(),
        };
        let made = picture(page, None, size, true).unwrap();
        (
            made["width"].as_u64().unwrap(),
            made["height"].as_u64().unwrap(),
        )
    }

    #[test]
    fn a_small_picture_fills_its_place_and_stays_small() {
        for (w, h) in [(1323, 1872), (3000, 2000), (900, 700)] {
            let (width, height) = sized(w, h, Size::Tile);
            assert!(width >= 420 && height >= 300, "{w}x{h}: {width}x{height}");
            assert!(width <= 1680 && height <= 1200, "{w}x{h}: {width}x{height}");
            let (width, height) = sized(w, h, Size::Thumb);
            assert!(width >= 316 && height >= 224, "{w}x{h}: {width}x{height}");
            assert!(width <= 1264 && height <= 896, "{w}x{h}: {width}x{height}");
        }
        // Smaller than its place: as it is. A long till slip: bounded in its length.
        assert_eq!(sized(60, 40, Size::Tile), (60, 40));
        assert!(sized(300, 6000, Size::Tile).1 <= 1200);
    }

    #[test]
    fn pixels_that_do_not_fit_the_page_are_refused() {
        let page = Pixels {
            width: 4,
            height: 4,
            gray: vec![0; 15],
            notes: String::new(),
        };
        assert!(picture(page, None, Size::Thumb, true).is_err());
    }

    /// A page of 600 x 800 with lines of writing: left, top, width.
    fn page(lines: &[[usize; 3]]) -> Pixels {
        let mut gray = vec![250; 600 * 800];
        for [x, y, wide] in lines {
            for row in *y..y + 8 {
                for at in (*x..x + wide).step_by(2) {
                    gray[row * 600 + at] = 20;
                }
            }
        }
        Pixels {
            width: 600,
            height: 800,
            gray,
            notes: String::new(),
        }
    }
    fn lines(from: usize, to: usize) -> Vec<[usize; 3]> {
        (from..to).step_by(14).map(|y| [70, y, 460]).collect()
    }
    fn cut(page: Pixels, size: Size, paper: bool) -> Option<[usize; 4]> {
        let made = picture(page, None, size, paper).unwrap();
        let at = |k: &str, of: f64| (made["cut"][k].as_f64().unwrap() * of).round() as usize;
        made["cut"].is_object().then(|| {
            [
                at("x", 600.0),
                at("y", 800.0),
                at("w", 600.0),
                at("h", 800.0),
            ]
        })
    }

    #[test]
    fn an_almost_empty_page_shows_what_is_written_on_it() {
        // One line in the lower half: large, and all of it.
        let [x, y, w, h] = cut(page(&[[200, 500, 180]]), Size::Thumb, true).unwrap();
        assert!((240..=270).contains(&w), "{w}");
        assert!(x <= 200 && x + w >= 380 && (460..=500).contains(&y) && y + h >= 508);
        // Text that begins below an empty half: from its first line, as wide as it is.
        let [x, y, w, _] = cut(page(&lines(450, 760)), Size::Thumb, true).unwrap();
        assert!(x <= 70 && x + w >= 530 && w < 540, "{x} {w}");
        assert!((400..=450).contains(&y), "{y}");
        // A page number, a speck and the shadow of an edge are not where the writing begins.
        let mut much = lines(480, 760);
        much.extend([[290, 30, 20], [400, 200, 2], [0, 100, 6]]);
        let [_, y, ..] = cut(page(&much), Size::Thumb, true).unwrap();
        assert!((430..=480).contains(&y), "{y}");
        // On the last line of the page nothing below it is asked for.
        let [_, y, _, h] = cut(page(&[[70, 780, 200]]), Size::Thumb, true).unwrap();
        assert!(y + h <= 800 && h >= 160, "{y} {h}");
    }

    #[test]
    fn a_full_page_a_photo_and_an_empty_one_stay_whole() {
        assert_eq!(cut(page(&lines(70, 740)), Size::Thumb, true), None);
        assert_eq!(cut(page(&[]), Size::Thumb, true), None);
        // A photo of the same is no page, and what is opened under its row shows all of it.
        assert_eq!(cut(page(&[[200, 500, 180]]), Size::Thumb, false), None);
        assert_eq!(cut(page(&[[200, 500, 180]]), Size::Part, true), None);
        let colour = vec![250; 600 * 800 * 3];
        let made = picture(page(&[[200, 500, 180]]), Some(colour), Size::Thumb, true).unwrap();
        assert_eq!(made["color"], true);
        assert!(made["cut"].is_object());
    }
}
