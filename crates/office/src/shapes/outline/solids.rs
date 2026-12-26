//! Frames, parts of a circle, and bodies seen from the side.
use super::pen::{FULL, Path, boxed, many, oval, reversed};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let circle = f.circle();
    let one = |p: Path| Some((vec![p], None));
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    let adj = |i: usize, usual: f64| (f.adjust)(i, usual);
    Some(match name {
        "diagStripe" => {
            let a = share(1, 50_000.0, 100_000.0);
            return one(many(&[(0.0, h * a), (w * a, 0.0), (w, 0.0), (0.0, h)]));
        }
        "corner" => {
            let (b, r) = (share(1, 50_000.0, 1e9) * s, share(2, 50_000.0, 1e9) * s);
            let (b, r) = (b.min(h), r.min(w));
            let p = [
                (0.0, 0.0),
                (r, 0.0),
                (r, h - b),
                (w, h - b),
                (w, h),
                (0.0, h),
            ];
            return one(many(&p));
        }
        "halfFrame" => {
            let (t, l) = (share(1, 33_333.0, 1e9) * s, share(2, 33_333.0, 1e9) * s);
            let (x, y) = (w - t * w / h.max(1e-9), h - l * h / w.max(1e-9));
            return one(many(&[
                (0.0, 0.0),
                (w, 0.0),
                (x, t),
                (l, t),
                (l, y),
                (0.0, h),
            ]));
        }
        "frame" => {
            let x = share(1, 12_500.0, 50_000.0) * s;
            let p = boxed(0.0, 0.0, w, h)
                .m(x, x)
                .l(x, h - x)
                .l(w - x, h - x)
                .l(w - x, x)
                .z();
            (vec![p], Some([x, x, w - x, h - x]))
        }
        "bevel" => {
            let x = share(1, 12_500.0, 50_000.0) * s;
            let side = |p: &[(f64, f64)], by| many(p).light(by);
            (
                vec![
                    boxed(x, x, w - x, h - x),
                    side(&[(0.0, 0.0), (w, 0.0), (w - x, x), (x, x)], 0.2),
                    side(&[(0.0, h), (x, h - x), (w - x, h - x), (w, h)], -0.2),
                    side(&[(0.0, 0.0), (x, x), (x, h - x), (0.0, h)], 0.4),
                    side(&[(w, 0.0), (w, h), (w - x, h - x), (w - x, x)], -0.4),
                ],
                Some([x, x, w - x, h - x]),
            )
        }
        "donut" => {
            let x = share(1, 25_000.0, 50_000.0) * s;
            let p = oval(0.0, 0.0, w, h)
                .m(x, my)
                .arc(mx - x, my - x, 180.0, -FULL)
                .z();
            (vec![p], circle)
        }
        "noSmoking" => {
            let x = share(1, 18_750.0, 50_000.0) * s;
            let (iw, ih) = (mx - x, my - x);
            let a = ih.atan2(iw).to_degrees();
            let gap = (x / 2.0 / ((iw + ih) / 2.0).max(1e-9))
                .clamp(0.0, 1.0)
                .asin()
                .to_degrees();
            let part = |from: f64| {
                let (start, sweep) = (from + gap, 180.0 - 2.0 * gap);
                let r = start.to_radians();
                Path::new()
                    .m(mx + iw * r.cos(), my + ih * r.sin())
                    .arc(iw, ih, start, sweep)
                    .z()
            };
            let mut p = oval(0.0, 0.0, w, h);
            for hole in [part(a), part(a + 180.0)] {
                p.d.extend(reversed(&hole.d));
            }
            (vec![p], circle)
        }
        "pie" | "chord" | "arc" => {
            let usual = match name {
                "pie" => (0.0, 16_200_000.0),
                "chord" => (2_700_000.0, 16_200_000.0),
                _ => (16_200_000.0, 0.0),
            };
            let (a, b) = (adj(1, usual.0) / 60_000.0, adj(2, usual.1) / 60_000.0);
            let mut sweep = (b - a).rem_euclid(FULL);
            if sweep == 0.0 {
                sweep = FULL;
            }
            let on = |deg: f64| {
                let t = deg.to_radians();
                let t = (mx * t.sin()).atan2(my * t.cos());
                (mx + mx * t.cos(), my + my * t.sin())
            };
            let from = on(a);
            let bow = |p: Path| p.m(from.0, from.1).arc(mx, my, a, sweep);
            match name {
                "pie" => (vec![bow(Path::new()).l(mx, my).z()], circle),
                "chord" => (vec![bow(Path::new()).z()], circle),
                _ => {
                    let mut face = bow(Path::new()).l(mx, my).z();
                    face.line = false;
                    (vec![face, bow(Path::open())], circle)
                }
            }
        }
        "blockArc" => {
            let (a, b) = (adj(1, 10_800_000.0) / 60_000.0, adj(2, 0.0) / 60_000.0);
            let thick = share(3, 25_000.0, 50_000.0) * s;
            let sweep = (b - a).rem_euclid(FULL);
            let on = |deg: f64, rx: f64, ry: f64| {
                let t = deg.to_radians();
                let t = (rx * t.sin()).atan2(ry * t.cos());
                (mx + rx * t.cos(), my + ry * t.sin())
            };
            let (ix, iy) = (mx - thick, my - thick);
            let (from, back) = (on(a, mx, my), on(b, ix, iy));
            let p = Path::new()
                .m(from.0, from.1)
                .arc(mx, my, a, sweep)
                .l(back.0, back.1)
                .arc(ix, iy, b, -sweep)
                .z();
            return one(p);
        }
        "can" | "flowChartMagneticDisk" => {
            let y = if name == "can" {
                share(1, 25_000.0, 1e9) * s / 2.0
            } else {
                h / 6.0
            }
            .min(my);
            let side = Path::new()
                .m(0.0, y)
                .arc(mx, y, 180.0, -180.0)
                .l(w, h - y)
                .arc(mx, y, 0.0, 180.0)
                .z();
            (
                vec![side, oval(0.0, 0.0, w, y * 2.0).light(0.4)],
                Some([0.0, y * 2.0, w, h - y]),
            )
        }
        "cube" => {
            let y = share(1, 25_000.0, 100_000.0) * s;
            (
                vec![
                    boxed(0.0, y, w - y, h),
                    many(&[(0.0, y), (y, 0.0), (w, 0.0), (w - y, y)]).light(0.2),
                    many(&[(w - y, y), (w, 0.0), (w, h - y), (w - y, h)]).light(-0.2),
                ],
                Some([0.0, y, w - y, h]),
            )
        }
        "foldedCorner" => {
            let d = share(1, 16_667.0, 50_000.0) * s;
            (
                vec![
                    many(&[(0.0, 0.0), (w, 0.0), (w, h - d), (w - d, h), (0.0, h)]),
                    many(&[(w - d, h), (w - d * 0.8, h - d * 0.8), (w, h - d)]).light(-0.2),
                ],
                Some([0.0, 0.0, w, h - d]),
            )
        }
        _ => return None,
    })
}
