//! Grey-page recognition independent of the executor used for the networks.

mod dictionary;
mod geometry;
mod pixels;
mod second;

pub use dictionary::Dictionary;
use geometry::{boxes, mini_box, sort_boxes};
use pixels::{Image, crop, normalized, resize};
pub use second::{Script, Second};

/// The page ceiling agreed for the scans step.
pub const MAX_PIXELS: usize = 50_000_000;
/// One finite, contiguous, row-major float array at the network boundary.
#[derive(Debug, Clone)]
pub struct Array {
    shape: Vec<usize>,
    values: Vec<f32>,
}

impl Array {
    pub fn new(shape: Vec<usize>, values: Vec<f32>) -> Result<Self, String> {
        let count = shape.iter().try_fold(1usize, |n, &d| n.checked_mul(d));
        if shape.is_empty()
            || shape.len() > 8
            || shape.iter().any(|&d| d > 64_000_000)
            || count != Some(values.len())
            || values.len() > 64_000_000
            || values.iter().any(|v| !v.is_finite())
        {
            return Err("invalid network array shape, size or nonfinite value".into());
        }
        Ok(Self { shape, values })
    }
    pub fn shape(&self) -> &[usize] {
        &self.shape
    }
    pub fn into_parts(self) -> (Vec<usize>, Vec<f32>) {
        (self.shape, self.values)
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
}

/// The only network operation recognition needs. Model loading belongs to its owner.
pub trait Network {
    fn run(&mut self, input: Array) -> Result<Array, String>;
}

/// A borrowed grey page; no file format or runtime enters this part.
#[derive(Clone, Copy)]
pub struct GrayPage<'a> {
    width: usize,
    height: usize,
    pixels: &'a [u8],
}
impl<'a> GrayPage<'a> {
    pub fn new(width: usize, height: usize, pixels: &'a [u8]) -> Result<Self, String> {
        let count = width.checked_mul(height);
        if count != Some(pixels.len())
            || pixels.len() > MAX_PIXELS
            || width > 50_000_000
            || height > 50_000_000
        {
            return Err("grey page dimensions/buffer disagree or exceed 50000000 pixels".into());
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub corners: [[f32; 2]; 4],
    pub confidence: f32,
}

/// PP-OCRv6 small, with PaddleOCR 3.7's general OCR pipeline settings.
/// Detection: minimum side 64, maximum side 4000, threshold .3, box .6, unclip 1.5.
/// Classification and recognition use batches of six; recognition score threshold is zero.
pub fn read_page(
    page: GrayPage<'_>,
    detector: &mut dyn Network,
    orientation: &mut dyn Network,
    reader: &mut dyn Network,
    dictionary: &Dictionary,
    seconds: &mut [Second<'_>],
) -> Result<Vec<Line>, String> {
    if page.width == 0 || page.height == 0 {
        return Ok(Vec::new());
    }
    let source = Image {
        width: page.width,
        height: page.height,
        pixels: page.pixels.to_vec(),
    };
    let (w, h) = detection_size(source.width, source.height);
    let padded;
    let det_source = if source.width + source.height < 64 {
        padded = source.pad(source.width.max(32), source.height.max(32));
        &padded
    } else {
        &source
    };
    let small = resize(det_source, w, h);
    let input = normalized(&[small], w, h, true)?;
    let pred = detector.run(input)?;
    if pred.shape() != [1, 1, h, w] {
        return Err(format!(
            "detector output shape {:?}, expected [1,1,{h},{w}]",
            pred.shape()
        ));
    }
    let mut quads = boxes(pred.values(), w, h, source.width, source.height)?;
    sort_boxes(&mut quads);
    // Keep only the six working crops. Even heavily overlapping detections do not retain
    // thousands of full-resolution copies of a page.
    let mut oriented: Vec<Option<Line>> = vec![None; quads.len()];
    // Lines the first reader left in doubt, with their width by their height.
    let mut open: Vec<(usize, f32)> = Vec::new();
    let mut order: Vec<(usize, f32)> = quads
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let (b, _) = mini_box(q)?;
            let (cw, ch) = pixels::crop_size(&b);
            // Clipping can collapse a box; give it a sorting ratio before crop skips it.
            let ratio = if ch as f32 / cw.max(1) as f32 >= 1.5 {
                ch as f32 / cw.max(1) as f32
            } else {
                cw as f32 / ch.max(1) as f32
            };
            Ok((i, ratio))
        })
        .collect::<Result<_, String>>()?;
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    for group in order.chunks(6) {
        let mut crops = Vec::new();
        let mut indices = Vec::new();
        for &(idx, _) in group {
            let (rect, _) = mini_box(&quads[idx])?;
            if let Some(image) = crop(&source, &rect)? {
                crops.push(image);
                indices.push(idx);
            }
        }
        if crops.is_empty() {
            continue;
        }
        let ori_images: Vec<_> = crops.iter().map(|im| resize(im, 160, 80)).collect();
        let angles = orientation.run(normalized(&ori_images, 160, 80, true)?)?;
        if angles.shape() != [crops.len(), 2] {
            return Err(format!("orientation output shape {:?}", angles.shape()));
        }
        let turned: Vec<bool> = (angles.values().as_chunks::<2>().0.iter())
            .map(|scores| scores[1] > scores[0])
            .collect();
        for (image, _) in crops.iter_mut().zip(turned).filter(|(_, t)| *t) {
            image.pixels.reverse();
        }
        let read = read_lines(&crops, reader, dictionary, false)?;
        for (((text, confidence), &idx), image) in read.into_iter().zip(&indices).zip(&crops) {
            let ratio = image.width as f32 / image.height.max(1) as f32;
            if second::doubtful(&text, confidence, ratio) {
                open.push((idx, ratio));
            }
            oriented[idx] = Some(Line {
                text,
                corners: quads[idx],
                confidence,
            });
        }
    }
    let open = second::in_turn(open);
    let mut asking = second::Asking::new(seconds.len());
    for group in open.chunks(6) {
        if asking.over() {
            break;
        }
        let mut lines = Vec::new();
        for &idx in group {
            let (rect, _) = mini_box(&quads[idx])?;
            // As it stands on the page: these readers find out themselves which way is up.
            if let (Some(image), Some(first)) = (crop(&source, &rect)?, &oriented[idx]) {
                lines.push((idx, first.text.as_str(), image));
            }
        }
        asking.ask(seconds, lines)?;
    }
    let answers = asking.answers;
    for (second, answers) in seconds.iter().zip(answers) {
        second::choose(&mut oriented, second.script, answers);
    }
    Ok(oriented.into_iter().flatten().collect())
}

/// The text and confidence of up to six lines standing upright. `room` leaves half a line's length
/// empty behind the longest, at least 640 pixels in all: the further readers were trained so.
fn read_lines(
    crops: &[Image],
    reader: &mut dyn Network,
    dictionary: &Dictionary,
    room: bool,
) -> Result<Vec<(String, f32)>, String> {
    let widths: Vec<usize> = crops
        .iter()
        .map(|im| {
            let width = 48. * im.width as f64 / im.height as f64;
            (if width > 320. {
                width as usize
            } else {
                width.ceil() as usize
            })
            .min(3200)
        })
        .collect();
    let input_width = widths
        .iter()
        .copied()
        .max()
        .ok_or("recognition batch has no widths after the nonempty crop check")?
        .max(320);
    let input_width = if room {
        (input_width + input_width / 2).clamp(640, 3200)
    } else {
        input_width
    };
    let mut input = vec![0.; crops.len() * 3 * 48 * input_width];
    for (n, (image, &width)) in crops.iter().zip(&widths).enumerate() {
        let scaled = resize(image, width, 48);
        for c in 0..3 {
            for y in 0..48 {
                for x in 0..width {
                    input[((n * 3 + c) * 48 + y) * input_width + x] =
                        (scaled.pixels[y * width + x] as f32 / 255. - 0.5) / 0.5;
                }
            }
        }
    }
    let result = reader.run(Array::new(vec![crops.len(), 3, 48, input_width], input)?)?;
    if result.shape().len() != 3
        || result.shape()[0] != crops.len()
        || result.shape()[2] != dictionary.len()
    {
        return Err(format!(
            "reader output shape {:?}, dictionary {}",
            result.shape(),
            dictionary.len()
        ));
    }
    let stride = result.shape()[1] * result.shape()[2];
    (0..crops.len())
        .map(|row| dictionary.decode(&result.values()[row * stride..(row + 1) * stride]))
        .collect()
}

fn detection_size(mut w: usize, mut h: usize) -> (usize, usize) {
    if w + h < 64 {
        w = w.max(32);
        h = h.max(32);
    }
    let ratio = if w.min(h) < 64 {
        64. / w.min(h) as f64
    } else {
        1.
    };
    let mut rw = (w as f64 * ratio) as usize;
    let mut rh = (h as f64 * ratio) as usize;
    if rw.max(rh) > 4000 {
        let ratio = 4000. / rw.max(rh) as f64;
        rw = (rw as f64 * ratio) as usize;
        rh = (rh as f64 * ratio) as usize;
    }
    (
        ((rw as f64 / 32.).round_ties_even() as usize * 32).max(32),
        ((rh as f64 / 32.).round_ties_even() as usize * 32).max(32),
    )
}
