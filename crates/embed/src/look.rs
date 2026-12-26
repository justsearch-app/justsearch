//! The steps around the picture model (EmbeddingGemma 2): a picture as the patches its first network
//! takes, the tokens standing for it, and the kept part of the answer (README, "Pictures").
use crate::Error;

/// A side of one patch, in pixels, and of the square of patches that makes one token.
const PATCH: usize = 16;
const POOL: usize = 3;
const CELL: usize = PATCH * POOL;
/// The most tokens for one picture; with 280, four times the work found hardly more (README).
pub const PICTURE_TOKENS: usize = 70;
/// Values of one patch.
pub const PATCH_VALUES: usize = PATCH * PATCH * 3;
/// Width of a token between the two networks.
pub const TOKEN_VALUES: usize = 512;
/// Values the model answers with, and the first ones kept.
pub const ANSWER_VALUES: usize = 768;
pub const KEPT_VALUES: usize = 256;
/// Pixels of the largest picture taken. More would only be averaged away.
pub const MAX_PIXELS: usize = 1_000_000;

const BEGIN: i64 = 255_999;
const PICTURE: i64 = 258_880;
const END: i64 = 258_882;

/// A picture as the first network takes it.
#[derive(Debug, PartialEq)]
pub struct Patches {
    /// `PATCH_VALUES` for each patch, row by row.
    pub values: Vec<f32>,
    /// Column and row of each patch.
    pub places: Vec<i64>,
    /// Tokens it becomes.
    pub tokens: usize,
}

impl Patches {
    pub fn count(&self) -> usize {
        self.places.len() / 2
    }

    /// The token numbers of a text that holds nothing but this picture.
    pub fn text(&self) -> Vec<i64> {
        let mut ids = vec![2, BEGIN];
        ids.extend(std::iter::repeat_n(PICTURE, self.tokens));
        ids.extend([END, 1]);
        ids
    }
}

/// Cells across and down for a picture of this shape: at most `PICTURE_TOKENS`, at least one each way.
fn cells(width: usize, height: usize) -> (usize, usize) {
    let (w, h) = (width as f64, height as f64);
    let factor = ((PICTURE_TOKENS * CELL * CELL) as f64 / (w * h)).sqrt();
    let across = (factor * w / CELL as f64) as usize;
    let down = (factor * h / CELL as f64) as usize;
    match (across, down) {
        (_, 0) => ((width / height).clamp(1, PICTURE_TOKENS), 1),
        (0, _) => (1, (height / width).clamp(1, PICTURE_TOKENS)),
        both => both,
    }
}

/// What each of `to` places takes from a line of `from` samples: the first sample and the shares
/// (Keys' cubic curve, widened when the line gets shorter, as Pillow's BICUBIC).
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f64 / to as f64;
    let wide = scale.max(1.0);
    let curve = |x: f64| {
        let x = x.abs();
        if x < 1.0 {
            (1.5 * x - 2.5) * x * x + 1.0
        } else if x < 2.0 {
            ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
        } else {
            0.0
        }
    };
    (0..to)
        .map(|n| {
            let middle = (n as f64 + 0.5) * scale;
            let first = (middle - 2.0 * wide + 0.5).max(0.0) as usize;
            let last = ((middle + 2.0 * wide + 0.5) as usize).min(from);
            let raw: Vec<f64> = (first..last)
                .map(|i| curve((i as f64 + 0.5 - middle) / wide))
                .collect();
            let sum: f64 = raw.iter().sum();
            (first, raw.iter().map(|v| (v / sum) as f32).collect())
        })
        .collect()
}

/// The picture resized and cut into patches. `rgb` holds three bytes for each pixel, row by row.
pub fn patches(width: usize, height: usize, rgb: &[u8]) -> Result<Patches, Error> {
    let pixels = width
        .checked_mul(height)
        .filter(|&n| n > 0 && n <= MAX_PIXELS);
    if pixels.and_then(|n| n.checked_mul(3)) != Some(rgb.len()) {
        return Err(Error::Picture(
            "size and pixels disagree or are out of range",
        ));
    }
    let (across, down) = cells(width, height);
    let (w, h) = (across * CELL, down * CELL);
    // Rows first, then columns.
    let columns = shares(width, w);
    let mut rows = Vec::with_capacity(w * height * 3);
    for line in rgb.chunks_exact(width * 3) {
        for (first, part) in &columns {
            let mut sum = [0f32; 3];
            for (pixel, share) in line[first * 3..].as_chunks::<3>().0.iter().zip(part) {
                for (s, &v) in sum.iter_mut().zip(pixel) {
                    *s += share * f32::from(v);
                }
            }
            rows.extend(sum.map(|v| v.round().clamp(0.0, 255.0)));
        }
    }
    let mut values = vec![0f32; w * h * 3];
    let across = across * POOL;
    for (y, (first, part)) in shares(height, h).into_iter().enumerate() {
        let mut line = vec![0f32; w * 3];
        for (row, share) in rows[first * w * 3..].chunks_exact(w * 3).zip(&part) {
            for (s, v) in line.iter_mut().zip(row) {
                *s += share * v;
            }
        }
        for (patch, part) in line.as_chunks::<{ PATCH * 3 }>().0.iter().enumerate() {
            let at = ((y / PATCH) * across + patch) * PATCH_VALUES + (y % PATCH) * PATCH * 3;
            for (to, v) in values[at..at + PATCH * 3].iter_mut().zip(part) {
                *to = v.round().clamp(0.0, 255.0) / 255.0;
            }
        }
    }
    let places = (0..down * POOL)
        .flat_map(|y| (0..across).flat_map(move |x| [x as i64, y as i64]))
        .collect();
    Ok(Patches {
        values,
        places,
        tokens: across / POOL * down,
    })
}

/// The part of an answer that is kept: its first values, brought to length one again. The model is
/// made for this (its card, "vector truncation").
pub fn kept(answer: &[f32]) -> Result<Vec<f32>, Error> {
    if answer.len() != ANSWER_VALUES {
        return Err(Error::Picture(
            "the answer of the picture model has another size",
        ));
    }
    let part = &answer[..KEPT_VALUES];
    let length = part
        .iter()
        .map(|&v| f64::from(v) * f64::from(v))
        .sum::<f64>()
        .sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err(Error::Picture(
            "the picture model answered without a direction",
        ));
    }
    Ok(part
        .iter()
        .map(|&v| (f64::from(v) / length) as f32)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_shape_within_the_tokens() {
        assert_eq!(cells(4032, 3024), (9, 7));
        assert_eq!(cells(3024, 4032), (7, 9));
        assert_eq!(cells(100, 100), (8, 8));
        assert_eq!(cells(10_000, 1), (70, 1));
        assert_eq!(cells(1, 10_000), (1, 70));
        assert_eq!(cells(1, 1), (8, 8));
    }

    #[test]
    fn patches_stand_where_their_pixels_were() -> Result<(), Error> {
        // Left half red, right half blue; 480 by 384 is 8 by 6 cells or more.
        let (w, h) = (480, 384);
        let rgb: Vec<u8> = (0..h)
            .flat_map(|_| (0..w).flat_map(|x| if x < w / 2 { [255, 0, 0] } else { [0, 0, 255] }))
            .collect();
        let got = patches(w, h, &rgb)?;
        let across = got.places.chunks(2).map(|p| p[0]).max().unwrap_or(0) as usize + 1;
        assert_eq!(got.count() * PATCH_VALUES, got.values.len());
        assert_eq!(got.tokens * 9, got.count());
        assert_eq!(got.text().len(), got.tokens + 4);
        for (n, patch) in got.values.chunks(PATCH_VALUES).enumerate() {
            assert_eq!(got.places[n * 2] as usize, n % across);
            assert_eq!(got.places[n * 2 + 1] as usize, n / across);
            let x = n % across;
            if x + 1 < across / 2 {
                assert_eq!(&patch[..3], [1.0, 0.0, 0.0], "patch {n}");
            } else if x > across / 2 {
                assert_eq!(&patch[PATCH_VALUES - 3..], [0.0, 0.0, 1.0], "patch {n}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_wrong_size_is_refused_before_any_work() {
        for (w, h, bytes) in [
            (0, 5, 0),
            (2, 2, 11),
            (1001, 1000, 3_003_000),
            (usize::MAX, 2, 6),
        ] {
            assert!(patches(w, h, &vec![0; bytes]).is_err(), "{w} {h}");
        }
    }

    #[test]
    fn the_kept_part_has_length_one() -> Result<(), Error> {
        let mut answer = vec![0f32; ANSWER_VALUES];
        answer[0] = 3.0;
        answer[1] = 4.0;
        answer[700] = 100.0;
        let part = kept(&answer)?;
        assert_eq!(part.len(), KEPT_VALUES);
        assert_eq!(&part[..3], [0.6, 0.8, 0.0]);
        assert!(kept(&[0.0; ANSWER_VALUES]).is_err());
        assert!(kept(&[1.0; 12]).is_err());
        Ok(())
    }
}
