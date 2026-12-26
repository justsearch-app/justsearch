//! Waves, ribbons and scrolls.
use super::pen::{Path, boxed, many, round};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    Some(match name {
        "wave" | "flowChartPunchedTape" | "doubleWave" => {
            let y = share(1, 12_500.0, 20_000.0) * h;
            let k = y * 10.0 / 3.0;
            let p = Path::new()
                .m(0.0, y)
                .c((w / 3.0, y - k), (w * 2.0 / 3.0, y + k), (w, y))
                .l(w, h - y)
                .c(
                    (w * 2.0 / 3.0, h - y + k),
                    (w / 3.0, h - y - k),
                    (0.0, h - y),
                )
                .z();
            (vec![p], Some([0.0, y * 2.0, w, h - y * 2.0]))
        }
        "ribbon2" | "ribbon" | "ellipseRibbon" | "ellipseRibbon2" => {
            // A band in front and its two ends behind.
            let up = name.ends_with('2');
            let d = share(1, 16_667.0, 33_333.0) * h;
            let x = (w - share(2, 50_000.0, 75_000.0) * w) / 2.0;
            let flip = |y: f64| if up { h - y } else { y };
            let end = |x0: f64, x1: f64, x2: f64| {
                many(&[
                    (x0, flip(0.0)),
                    (x1, flip(0.0)),
                    (x1, flip(h - d)),
                    (x0, flip(h - d)),
                    (x2, flip((h - d) / 2.0)),
                ])
                .light(-0.2)
            };
            let (a, b) = (flip(d).min(flip(h)), flip(d).max(flip(h)));
            (
                vec![
                    end(0.0, x + w / 8.0, w / 8.0),
                    end(w, w - x - w / 8.0, w - w / 8.0),
                    boxed(x, a, w - x, b),
                ],
                Some([x, a, w - x, b]),
            )
        }
        "horizontalScroll" | "verticalScroll" => {
            let r = share(1, 12_500.0, 25_000.0) * s;
            let (frame, text) = if name.starts_with('h') {
                (
                    round(0.0, r, w, h - r, [r / 2.0; 4]),
                    [r, r * 2.0, w - r, h - r * 2.0],
                )
            } else {
                (
                    round(r, 0.0, w - r, h, [r / 2.0; 4]),
                    [r * 2.0, r, w - r * 2.0, h - r],
                )
            };
            (vec![frame], Some(text))
        }
        _ => return None,
    })
}
