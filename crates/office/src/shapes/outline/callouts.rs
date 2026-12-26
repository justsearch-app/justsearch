//! What is said, with a tail to who says it.
use super::pen::{FULL, Path, boxed};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let inset = |r: f64| f.inset(r);
    let circle = f.circle();
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    let adj = |i: usize, usual: f64| (f.adjust)(i, usual);
    let tail = |x: f64, y: f64| f.tail(x, y);
    Some(match name {
        "wedgeRectCallout" | "wedgeRoundRectCallout" => {
            let (x, y) = tail(-20_833.0, 62_500.0);
            let r = if name == "wedgeRoundRectCallout" {
                share(3, 16_667.0, 50_000.0) * s
            } else {
                0.0
            };
            let text = inset(r);
            // The tail grows out of the side it points past, at that side's nearer half.
            let (dx, dy) = (x - mx, y - my);
            let wide = dx.abs() * h > dy.abs() * w;
            let near = |long: f64, d: f64| {
                if d > 0.0 {
                    (long * 7.0 / 12.0, long * 10.0 / 12.0)
                } else {
                    (long * 2.0 / 12.0, long * 5.0 / 12.0)
                }
            };
            let mut p = Path::new().m(0.0, r).arc(r, r, 180.0, 90.0);
            let (a, b) = near(w, dx);
            let (c, d) = near(h, dy);
            if !wide && dy < 0.0 {
                p = p.l(a, 0.0).l(x, y).l(b, 0.0);
            }
            p = p.l(w - r, 0.0).arc(r, r, 270.0, 90.0);
            if wide && dx > 0.0 {
                p = p.l(w, c).l(x, y).l(w, d);
            }
            p = p.l(w, h - r).arc(r, r, 0.0, 90.0);
            if !wide && dy >= 0.0 {
                p = p.l(b, h).l(x, y).l(a, h);
            }
            p = p.l(r, h).arc(r, r, 90.0, 90.0);
            if wide && dx <= 0.0 {
                p = p.l(0.0, d).l(x, y).l(0.0, c);
            }
            (vec![p.z()], text)
        }
        "wedgeEllipseCallout" => {
            let (x, y) = tail(-20_833.0, 62_500.0);
            let a = ((y - my) * w).atan2((x - mx) * h).to_degrees();
            let on = |deg: f64| {
                let t = deg.to_radians();
                (mx + mx * t.cos(), my + my * t.sin())
            };
            let seen = |deg: f64| {
                let t = deg.to_radians();
                (my * t.sin()).atan2(mx * t.cos()).to_degrees()
            };
            let from = on(a + 11.0);
            let sweep = (seen(a - 11.0) - seen(a + 11.0)).rem_euclid(FULL);
            let p = Path::new()
                .m(x, y)
                .l(from.0, from.1)
                .arc(mx, my, seen(a + 11.0), sweep)
                .z();
            (vec![p], circle)
        }
        n if n.starts_with("borderCallout")
            || n.starts_with("callout")
            || n.starts_with("accent") =>
        {
            let lines = n
                .chars()
                .last()
                .and_then(|c| c.to_digit(10))
                .unwrap_or(1)
                .min(3) as usize;
            let usual = [
                18_750.0, -8_333.0, 18_750.0, -16_667.0, 112_500.0, -46_667.0,
            ];
            let mut to = Path::open();
            for i in 0..=lines {
                let last = [112_500.0, -38_333.0];
                let at = |k: usize| {
                    let usual = if lines == 1 && i == 1 {
                        last[k]
                    } else {
                        usual[(2 * i + k).min(5)]
                    };
                    adj(2 * i + k + 1, usual) / 100_000.0
                };
                let (y, x) = (at(0) * h, at(1) * w);
                to = if i == 0 { to.m(x, y) } else { to.l(x, y) };
            }
            let mut frame = boxed(0.0, 0.0, w, h);
            frame.line = n.starts_with("borderCallout") || n.starts_with("accentBorder");
            (vec![frame, to], None)
        }
        _ => return None,
    })
}
