// Behavior adapted from PaddleX, Copyright (c) 2024 PaddlePaddle Authors.
// Licensed under Apache-2.0; see ../LICENSE-PADDLEX.
use crate::Array;
use crate::geometry::Quad;

#[derive(Clone)]
pub(crate) struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}
impl Image {
    pub fn pad(&self, width: usize, height: usize) -> Self {
        let mut pixels = vec![0; width * height];
        for y in 0..self.height {
            pixels[y * width..y * width + self.width]
                .copy_from_slice(&self.pixels[y * self.width..(y + 1) * self.width]);
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

pub(crate) fn resize(image: &Image, width: usize, height: usize) -> Image {
    let mut pixels = vec![0; width * height];
    #[cfg(feature = "planted")]
    let full_precision = std::env::var("JSR_PLANT").as_deref() == Ok("full-precision-resize");
    let axis = |n: usize, src: usize, dst: usize| {
        let v = ((n as f64 + 0.5) * src as f64 / dst as f64 - 0.5) as f32;
        let base = v.floor() as isize;
        let frac = if base < 0 || base >= src as isize - 1 {
            0.
        } else {
            v - base as f32
        };
        let base = base.clamp(0, src as isize - 1) as usize;
        (
            base,
            (base + 1).min(src - 1),
            ((1. - frac) * 2048.).round_ties_even() as u32,
            (frac * 2048.).round_ties_even() as u32,
        )
    };
    let xs: Vec<_> = (0..width).map(|x| axis(x, image.width, width)).collect();
    for y in 0..height {
        let (y0, y1, b0, b1) = axis(y, image.height, height);
        for (x, &(x0, x1, a0, a1)) in xs.iter().enumerate() {
            let top = image.pixels[y0 * image.width + x0] as u32 * a0
                + image.pixels[y0 * image.width + x1] as u32 * a1;
            let bottom = image.pixels[y1 * image.width + x0] as u32 * a0
                + image.pixels[y1 * image.width + x1] as u32 * a1;
            // OpenCV's 8-bit vertical kernel rounds the intermediate rows,
            // rather than rounding a full-precision bilinear sum once.
            pixels[y * width + x] =
                (((((top >> 4) * b0) >> 16) + (((bottom >> 4) * b1) >> 16) + 2) >> 2) as u8;
            #[cfg(feature = "planted")]
            if full_precision {
                pixels[y * width + x] = ((top * b0 + bottom * b1 + (1 << 21)) >> 22) as u8;
            }
        }
    }
    Image {
        width,
        height,
        pixels,
    }
}

pub(crate) fn normalized(
    images: &[Image],
    width: usize,
    height: usize,
    imagenet: bool,
) -> Result<Array, String> {
    let means = [0.485f32, 0.456, 0.406];
    let stds = [0.229f32, 0.224, 0.225];
    let mut values = Vec::with_capacity(images.len() * 3 * height * width);
    for image in images {
        for c in 0..3 {
            let (alpha, beta) = if imagenet {
                ((1. / 255.) / stds[c], -means[c] / stds[c])
            } else {
                (2. / 255., -1.)
            };
            values.extend(image.pixels.iter().map(|&p| p as f32 * alpha + beta));
        }
    }
    Array::new(vec![images.len(), 3, height, width], values)
}

pub(crate) fn crop_size(q: &Quad) -> (usize, usize) {
    let dist = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    (
        dist(q[0], q[1]).max(dist(q[2], q[3])) as usize,
        dist(q[0], q[3]).max(dist(q[1], q[2])) as usize,
    )
}

fn cubic(x: f32) -> [f32; 4] {
    let a = -0.75;
    let c0 = ((a * (x + 1.) - 5. * a) * (x + 1.) + 8. * a) * (x + 1.) - 4. * a;
    let c1 = ((a + 2.) * x - (a + 3.)) * x * x + 1.;
    let z = 1. - x;
    let c2 = ((a + 2.) * z - (a + 3.)) * z * z + 1.;
    [c0, c1, c2, 1. - c0 - c1 - c2]
}

pub(crate) fn crop(source: &Image, q: &Quad) -> Result<Option<Image>, String> {
    let (width, height) = crop_size(q);
    if width == 0 || height == 0 {
        return Ok(None);
    }
    if width
        .checked_mul(height)
        .is_none_or(|n| n > crate::MAX_PIXELS)
    {
        return Err("line crop exceeds 50000000 pixels".into());
    }
    // q is a minimum-area rectangle, so the inverse perspective transform is affine.
    let mut pixels = vec![0; width * height];
    for y in 0..height {
        for x in 0..width {
            let sx = q[0][0] as f64
                + (q[1][0] - q[0][0]) as f64 * x as f64 / width as f64
                + (q[3][0] - q[0][0]) as f64 * y as f64 / height as f64;
            let sy = q[0][1] as f64
                + (q[1][1] - q[0][1]) as f64 * x as f64 / width as f64
                + (q[3][1] - q[0][1]) as f64 * y as f64 / height as f64;
            let ix = (sx * 32.).round_ties_even() as isize;
            let iy = (sy * 32.).round_ties_even() as isize;
            let bx = ix.div_euclid(32);
            let by = iy.div_euclid(32);
            let cx = cubic(ix.rem_euclid(32) as f32 / 32.);
            let cy = cubic(iy.rem_euclid(32) as f32 / 32.);
            let mut total = 0i32;
            let mut weights = [[0i32; 4]; 4];
            let mut sum = 0;
            for j in 0..4 {
                for i in 0..4 {
                    weights[j][i] = (cx[i] * cy[j] * 32768.).round_ties_even() as i32;
                    sum += weights[j][i];
                }
            }
            if sum != 32768 {
                let mut pos = (1, 1);
                for j in 1..3 {
                    for i in 1..3 {
                        if (sum > 32768 && weights[j][i] < weights[pos.0][pos.1])
                            || (sum < 32768 && weights[j][i] > weights[pos.0][pos.1])
                        {
                            pos = (j, i);
                        }
                    }
                }
                weights[pos.0][pos.1] += 32768 - sum;
            }
            for (j, row) in weights.iter().enumerate() {
                for (i, &weight) in row.iter().enumerate() {
                    let px = (bx + i as isize - 1).clamp(0, source.width as isize - 1) as usize;
                    let py = (by + j as isize - 1).clamp(0, source.height as isize - 1) as usize;
                    total += source.pixels[py * source.width + px] as i32 * weight;
                }
            }
            // Cubic interpolation can overshoot the pixel range, even with valid inputs.
            pixels[y * width + x] = ((total + 16384) >> 15).clamp(0, 255) as u8;
        }
    }
    if height as f32 / width as f32 >= 1.5 {
        let mut rotated = vec![0; pixels.len()];
        for y in 0..height {
            for x in 0..width {
                rotated[(width - 1 - x) * height + y] = pixels[y * width + x];
            }
        }
        Ok(Some(Image {
            width: height,
            height: width,
            pixels: rotated,
        }))
    } else {
        Ok(Some(Image {
            width,
            height,
            pixels,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilinear_u8_matches_opencv_integer_row_rounding() {
        // Golden bytes from OpenCV 4.10 cvResize, INTER_LINEAR, CV_8UC1; this input
        // exercises fractional horizontal/vertical weights and replicated edges.
        let source = Image {
            width: 3,
            height: 3,
            pixels: vec![17, 199, 38, 87, 228, 3, 2, 149, 217],
        };
        assert_eq!(
            resize(&source, 7, 5).pixels,
            vec![
                17, 43, 121, 199, 130, 61, 38, 45, 69, 140, 210, 130, 51, 24, 87, 107, 168, 228,
                132, 35, 3, 36, 57, 119, 180, 159, 138, 131, 2, 23, 86, 149, 178, 207, 217
            ]
        );
    }
}
