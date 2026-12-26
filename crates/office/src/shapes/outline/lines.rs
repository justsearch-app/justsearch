//! Lines that join, and braces.
use super::pen::{Path, mirrored};
use super::{Frame, Known};
use std::f64::consts::FRAC_1_SQRT_2;

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let one = |p: Path| Some((vec![p], None));
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    let adj = |i: usize, usual: f64| (f.adjust)(i, usual);
    Some(match name {
        "line" | "straightConnector1" | "lineInv" => {
            let p = Path::open();
            return one(if name == "lineInv" {
                p.m(0.0, h).l(w, 0.0)
            } else {
                p.m(0.0, 0.0).l(w, h)
            });
        }
        "bentConnector2" => return one(Path::open().m(0.0, 0.0).l(w, 0.0).l(w, h)),
        "bentConnector3" | "bentConnector4" | "bentConnector5" => {
            let x = adj(1, 50_000.0) / 100_000.0 * w;
            let p = Path::open().m(0.0, 0.0).l(x, 0.0);
            return one(match name {
                "bentConnector3" => p.l(x, h).l(w, h),
                "bentConnector4" => {
                    let y = adj(2, 50_000.0) / 100_000.0 * h;
                    p.l(x, y).l(w, y).l(w, h)
                }
                _ => {
                    let y = adj(2, 50_000.0) / 100_000.0 * h;
                    let x2 = adj(3, 50_000.0) / 100_000.0 * w;
                    p.l(x, y).l(x2, y).l(x2, h).l(w, h)
                }
            });
        }
        "curvedConnector2" => {
            return one(Path::open().m(0.0, 0.0).c((mx, 0.0), (w, my), (w, h)));
        }
        "curvedConnector3" | "curvedConnector4" | "curvedConnector5" => {
            let x = adj(1, 50_000.0) / 100_000.0 * w;
            let p = Path::open()
                .m(0.0, 0.0)
                .c((x / 2.0, 0.0), (x, h / 4.0), (x, my))
                .c((x, h * 0.75), ((x + w) / 2.0, h), (w, h));
            return one(p);
        }
        "leftBrace" | "rightBrace" | "leftBracket" | "rightBracket" => {
            let right = name.starts_with("right");
            let y = (share(1, 8_333.0, 100_000.0) * s).min(my);
            let p = if name.ends_with("Bracket") {
                Path::open()
                    .m(w, h)
                    .arc(w, y, 90.0, 90.0)
                    .l(0.0, y)
                    .arc(w, y, 180.0, 90.0)
            } else {
                let at = share(2, 50_000.0, 100_000.0) * h;
                Path::open()
                    .m(w, h)
                    .arc(mx, y, 90.0, 90.0)
                    .l(mx, (at + y).min(h - y))
                    .arc(mx, y, 0.0, -90.0)
                    .arc(mx, y, 90.0, -90.0)
                    .l(mx, y)
                    .arc(mx, y, 180.0, 90.0)
            };
            // Its words stand on the hollow side of it.
            let (wide, y) = if name.ends_with("Brace") {
                (mx, y)
            } else {
                (w, y)
            };
            let (x, high) = (wide * FRAC_1_SQRT_2, y * (1.0 - FRAC_1_SQRT_2));
            let (l, r) = if right { (0.0, x) } else { (w - x, w) };
            let p = if right { mirrored(p, w) } else { p };
            return Some((vec![p], Some([l, high, r, h - high])));
        }
        "bracketPair" | "bracePair" => {
            let r = share(
                1,
                if name == "bracePair" {
                    8_333.0
                } else {
                    16_667.0
                },
                50_000.0,
            ) * s;
            let half = if name == "bracePair" {
                Path::open()
                    .m(r * 2.0, h)
                    .arc(r, r, 90.0, 90.0)
                    .l(r, my + r)
                    .arc(r, r, 0.0, -90.0)
                    .arc(r, r, 90.0, -90.0)
                    .l(r, r)
                    .arc(r, r, 180.0, 90.0)
            } else {
                Path::open()
                    .m(r, h)
                    .arc(r, r, 90.0, 90.0)
                    .l(0.0, r)
                    .arc(r, r, 180.0, 90.0)
            };
            (vec![half.clone(), mirrored(half, w)], None)
        }
        _ => return None,
    })
}
