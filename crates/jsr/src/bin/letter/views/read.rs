//! Lines read from the picture of a page: where they stand, and what they say that the page does not.
use jsr_scans::page_mark::ReadLine;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Those lines where they stand in what is shown, `scale` times as large as it was read.
pub fn placed(lines: &[ReadLine], scale: Option<f64>) -> Vec<Value> {
    let Some(scale) = scale else {
        return Vec::new();
    };
    lines
        .iter()
        .map(|l| {
            let place = l.rect.map(|v| (f64::from(v) * scale * 10.0).round() / 10.0);
            if l.goes_on {
                json!([l.text, place, true])
            } else {
                json!([l.text, place])
            }
        })
        .collect()
}

/// What recognition read on a page beyond the page's own words, for counting: each word the page
/// says itself is taken away once.
pub fn unsaid(own: &str, lines: &[ReadLine]) -> String {
    let plain = |word: &str| -> String {
        let letters = word.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let mut said: HashMap<String, usize> = HashMap::new();
    if !jsr_engine::plant("desktop-scan-words-twice") {
        for word in own.split_whitespace() {
            *said.entry(plain(word)).or_default() += 1;
        }
    }
    let mut more = String::new();
    for line in lines {
        // The window joins a word broken at a line's end only where the saved text does.
        let mut sign = if line.goes_on || !more.ends_with('-') {
            '\n'
        } else {
            ' '
        };
        for word in line.text.split_whitespace() {
            match said.get_mut(&plain(word)) {
                Some(left) if *left > 0 => *left -= 1,
                _ => {
                    more.push(sign);
                    more.push_str(word);
                    sign = ' ';
                }
            }
        }
    }
    more
}

/// The picture on a slide was read as it lies there, with 144 dots per inch.
pub fn slide_point() -> f64 {
    if jsr_engine::plant("desktop-slide-picture-misplaced") {
        1.0
    } else {
        0.5
    }
}

/// From the drawing of a PDF page that was read to the one that is shown.
pub fn drawn(lines: &[ReadLine], (w, h): (f64, f64), width: f64) -> Option<f64> {
    let pixels = jsr_engine::Bounds::default().pixels;
    let (dpi, wide, high) = jsr_render::raster(w, h, jsr_render::DEFAULT_DPI, pixels)?;
    let scale = over(lines, (wide, high), 72.0 / dpi * wide * width / w)?;
    if jsr_engine::plant("desktop-scan-line-misplaced") {
        return Some(width / w);
    }
    Some(scale)
}

/// The same from the size of what was read, which may have been turned to read it: which way,
/// the window finds from the picture. Outside it, no place is better than a wrong one.
pub fn over(lines: &[ReadLine], (wide, high): (f64, f64), width: f64) -> Option<f64> {
    let inside = |(w, h): (f64, f64)| {
        let out = |l: &ReadLine| f64::from(l.rect[2]) > w + 1.0 || f64::from(l.rect[3]) > h + 1.0;
        !lines.iter().any(out)
    };
    (wide > 0.0 && (inside((wide, high)) || inside((high, wide)))).then_some(width / wide)
}
