//! Boxes with other corners, and forms with few sides.
use super::pen::{Path, many, oval, round, snipped, star_even};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let inset = |r: f64| f.inset(r);
    let circle = f.circle();
    let one = |p: Path| Some((vec![p], None));
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    Some(match name {
        "roundRect" | "flowChartAlternateProcess" => {
            let r = share(1, 16_667.0, 50_000.0) * s;
            (vec![round(0.0, 0.0, w, h, [r; 4])], inset(r))
        }
        "round1Rect" => {
            let r = share(1, 16_667.0, 50_000.0) * s;
            (vec![round(0.0, 0.0, w, h, [0.0, r, 0.0, 0.0])], None)
        }
        "round2SameRect" => {
            let (a, b) = (
                share(1, 16_667.0, 50_000.0) * s,
                share(2, 0.0, 50_000.0) * s,
            );
            (vec![round(0.0, 0.0, w, h, [a, a, b, b])], None)
        }
        "round2DiagRect" => {
            let (a, b) = (
                share(1, 16_667.0, 50_000.0) * s,
                share(2, 0.0, 50_000.0) * s,
            );
            (vec![round(0.0, 0.0, w, h, [a, b, a, b])], inset(a.max(b)))
        }
        "snip1Rect" => {
            let r = share(1, 16_667.0, 50_000.0) * s;
            (vec![snipped(w, h, [0.0, r, 0.0, 0.0])], None)
        }
        "snip2SameRect" => {
            let (a, b) = (
                share(1, 16_667.0, 50_000.0) * s,
                share(2, 0.0, 50_000.0) * s,
            );
            (vec![snipped(w, h, [a, a, b, b])], None)
        }
        "snip2DiagRect" => {
            let (a, b) = (
                share(1, 0.0, 50_000.0) * s,
                share(2, 16_667.0, 50_000.0) * s,
            );
            (vec![snipped(w, h, [a, b, a, b])], None)
        }
        "snipRoundRect" => {
            let (a, b) = (
                share(1, 16_667.0, 50_000.0) * s,
                share(2, 16_667.0, 50_000.0) * s,
            );
            let path = Path::new()
                .m(0.0, a)
                .arc(a, a, 180.0, 90.0)
                .l(w - b, 0.0)
                .l(w, b)
                .l(w, h)
                .l(0.0, h)
                .z();
            return one(path);
        }
        "plaque" => {
            let r = share(1, 16_667.0, 50_000.0) * s;
            let path = Path::new()
                .m(0.0, r)
                .arc(r, r, 90.0, -90.0)
                .l(w - r, 0.0)
                .arc(r, r, 180.0, -90.0)
                .l(w, h - r)
                .arc(r, r, 270.0, -90.0)
                .l(r, h)
                .arc(r, r, 0.0, -90.0)
                .z();
            (vec![path], inset(r * 2.4))
        }
        "ellipse" | "flowChartConnector" => (vec![oval(0.0, 0.0, w, h)], circle),
        "triangle" | "isosTriangle" | "flowChartExtract" => {
            let x = share(1, 50_000.0, 100_000.0) * w;
            (
                vec![many(&[(0.0, h), (x, 0.0), (w, h)])],
                Some([x / 2.0, my, x / 2.0 + mx, h]),
            )
        }
        "flowChartMerge" => (
            vec![many(&[(0.0, 0.0), (w, 0.0), (mx, h)])],
            Some([w / 4.0, 0.0, w * 0.75, my]),
        ),
        "rtTriangle" => (
            vec![many(&[(0.0, h), (0.0, 0.0), (w, h)])],
            Some([w / 12.0, h * 7.0 / 12.0, w * 7.0 / 12.0, h * 11.0 / 12.0]),
        ),
        "diamond" | "flowChartDecision" => (
            vec![many(&[(0.0, my), (mx, 0.0), (w, my), (mx, h)])],
            Some([w / 4.0, h / 4.0, w * 0.75, h * 0.75]),
        ),
        "parallelogram" | "flowChartInputOutput" => {
            let x = if name == "parallelogram" {
                (share(1, 25_000.0, 1e9) * s).min(w)
            } else {
                w / 5.0
            };
            (
                vec![many(&[(0.0, h), (x, 0.0), (w, 0.0), (w - x, h)])],
                Some([x / 2.0, h / 12.0, w - x / 2.0, h * 11.0 / 12.0]),
            )
        }
        "trapezoid" => {
            let x = (share(1, 25_000.0, 1e9) * s).min(mx);
            (
                vec![many(&[(0.0, h), (x, 0.0), (w - x, 0.0), (w, h)])],
                Some([
                    x * 2.0 / 3.0,
                    h * x / w.max(1e-9) * 2.0 / 3.0,
                    w - x * 2.0 / 3.0,
                    h,
                ]),
            )
        }
        "flowChartManualOperation" => (
            vec![many(&[(0.0, 0.0), (w, 0.0), (w * 0.8, h), (w * 0.2, h)])],
            Some([w / 5.0, 0.0, w * 0.8, h]),
        ),
        "flowChartManualInput" => (
            vec![many(&[(0.0, h / 5.0), (w, 0.0), (w, h), (0.0, h)])],
            Some([0.0, h / 5.0, w, h]),
        ),
        "flowChartPreparation" | "hexagon" => {
            let x = if name == "hexagon" {
                (share(1, 25_000.0, 1e9) * s).min(mx)
            } else {
                w / 5.0
            };
            (
                vec![many(&[
                    (0.0, my),
                    (x, 0.0),
                    (w - x, 0.0),
                    (w, my),
                    (w - x, h),
                    (x, h),
                ])],
                Some([x * 0.7, h * 0.12, w - x * 0.7, h * 0.88]),
            )
        }
        "pentagon" => {
            let a = [
                (0.0, 0.382),
                (0.5, 0.0),
                (1.0, 0.382),
                (0.809, 1.0),
                (0.191, 1.0),
            ];
            (
                vec![many(&a.map(|(x, y)| (x * w, y * h)))],
                Some([w * 0.191, h * 0.236, w * 0.809, h]),
            )
        }
        "heptagon" => return one(star_even(w, h, 7)),
        "decagon" => return one(star_even(w, h, 10)),
        "dodecagon" => return one(star_even(w, h, 12)),
        "octagon" => {
            let x = share(1, 29_289.0, 50_000.0) * s;
            (
                vec![snipped(w, h, [x; 4])],
                Some([x / 2.0, x / 2.0, w - x / 2.0, h - x / 2.0]),
            )
        }
        _ => return None,
    })
}
