//! What the helper says, checked, and what the window gets of it.
use super::why::{NO_PAGE, SLOW_PAGE, TOO_LARGE};
use super::{WIDEST, Want};
use crate::slide_wire::About;
use jsr_scans::drawing::{Drawing, Viewed};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// What a helper says about a page. It has read a stranger's document: only this form passes.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    text: String,
    before: String,
    rect: [f64; 4],
    edges: Vec<f64>,
    seen: bool,
    dark: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    words: Vec<Word>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sizes {
    pub pages: usize,
    pub sizes: Vec<(f64, f64)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pieces {
    pub pieces: u32,
    pub cut: bool,
}

/// Kind, number or table, how deep in lists and in quotes, words.
pub type Shown = (Shape, Option<More>, u8, u8, Vec<(String, u8)>);
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Title,
    H,
    P,
    Li,
    Code,
    Plain,
    Hr,
    Gap,
    Hidden,
    Table,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub enum More {
    Number(u32),
    Table {
        head: bool,
        rows: Vec<Vec<Vec<(String, u8)>>>,
        wide: Vec<u8>,
    },
}

/// A picture out of a file, as the window gets it.
pub fn painted(rgb: &[u8], (width, height): (u32, u32), notes: &str) -> Option<Value> {
    let about = serde_json::from_str::<About>(notes).ok()?;
    let png = with_clear(rgb, width as usize, height as usize, &about)?;
    Some(json!({"png":png,"wide":about.size.0,"high":about.size.1}))
}

/// The asked width, or the widest that keeps the page within the drawing's limit.
pub fn fitting(width: u32, w: f64, h: f64, pixels: u64) -> u32 {
    let widest = if jsr_engine::plant("desktop-page-without-limit") {
        f64::MAX
    } else {
        (pixels as f64 * 0.98 * w / h).sqrt()
    };
    f64::from(width.clamp(40, WIDEST)).min(widest).max(1.0) as u32
}

/// What a helper says of a piece of its file, in words.
pub fn told(draw: &mut Drawing, ask: u8, piece: u32) -> Option<String> {
    match draw.view(ask, piece, 0) {
        Ok(Viewed::Answer { notes, .. }) => Some(notes),
        _ => None,
    }
}

pub fn page(want: Want, answer: Viewed) -> Value {
    let mut data = json!({"page":want.page,"asked":want.width});
    let slow = answer == Viewed::Timeout && !jsr_engine::plant("desktop-slow-page-called-broken");
    let shown = match answer {
        Viewed::Answer {
            width,
            height,
            rgb,
            notes,
        } => crate::preview::encode(&rgb, width as usize, height as usize, true).and_then(|png| {
            let words: Words = serde_json::from_str(&notes).map_err(|_| NO_PAGE)?;
            data["width"] = json!(width);
            data["height"] = json!(height);
            data["png"] = json!(png);
            data["words"] = json!(words.words);
            Ok(())
        }),
        Viewed::OverPixels => Err(TOO_LARGE.into()),
        _ if slow => Err(SLOW_PAGE.to_owned()),
        _ => Err(NO_PAGE.to_owned()),
    };
    if let Err(message) = shown {
        data["error"] = json!(message);
        data["again"] = json!(slow);
    }
    data
}

/// A picture as the helper sent it: its colours, then in further rows how much of each point is
/// there.
pub fn with_clear(rgb: &[u8], wide: usize, rows: usize, about: &About) -> Option<String> {
    let points = wide.checked_mul(about.high)?;
    let whole = rows
        == about.high
            + if about.clear {
                about.high.div_ceil(3)
            } else {
                0
            };
    if !whole || rgb.len() != wide * rows * 3 || points == 0 {
        return None;
    }
    let (colors, cover) = rgb.split_at_checked(points * 3)?;
    if !about.clear {
        return crate::preview::encode(colors, wide, about.high, true).ok();
    }
    let mut all = Vec::new();
    all.try_reserve_exact(points * 4).ok()?;
    for (c, a) in colors.as_chunks::<3>().0.iter().zip(cover) {
        all.extend([c[0], c[1], c[2], *a]);
    }
    crate::preview::encode_clear(&all, wide, about.high).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_took_too_long_can_be_asked_for_again() {
        let want: Want = serde_json::from_value(json!({"page":1,"width":800})).unwrap();
        let told = |answer| page(want, answer);
        let slow = told(Viewed::Timeout);
        assert_eq!(slow["error"], SLOW_PAGE);
        assert_eq!(slow["again"], true);
        for broken in [Viewed::Died, Viewed::Failed("no such page".into())] {
            let told = told(broken);
            assert_eq!(told["error"], NO_PAGE);
            assert_eq!(told["again"], false);
        }
    }
}
