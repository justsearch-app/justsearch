//! Stars and small drawings.
use super::pen::{Path, many, oval, star};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let circle = f.circle();
    let one = |p: Path| Some((vec![p], None));
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    Some(match name {
        "star4" => (vec![star(w, h, 4, share(1, 12_500.0, 50_000.0))], None),
        "star5" => (
            vec![star(w, h, 5, share(1, 19_098.0, 50_000.0))],
            Some([w * 0.309, h * 0.382, w * 0.691, h * 0.764]),
        ),
        "star6" => (vec![star(w, h, 6, share(1, 28_868.0, 50_000.0))], None),
        "star7" => (vec![star(w, h, 7, share(1, 34_601.0, 50_000.0))], None),
        "star8" => (vec![star(w, h, 8, share(1, 37_500.0, 50_000.0))], None),
        "star10" => (vec![star(w, h, 10, share(1, 42_533.0, 50_000.0))], None),
        "star12" => (vec![star(w, h, 12, share(1, 37_500.0, 50_000.0))], None),
        "star16" => (vec![star(w, h, 16, share(1, 37_500.0, 50_000.0))], circle),
        "star24" => (vec![star(w, h, 24, share(1, 37_500.0, 50_000.0))], circle),
        "star32" => (vec![star(w, h, 32, share(1, 37_500.0, 50_000.0))], circle),
        "irregularSeal1" => (
            vec![star(w, h, 12, 0.32)],
            Some([w * 0.22, h * 0.29, w * 0.78, h * 0.71]),
        ),
        "irregularSeal2" => (
            vec![star(w, h, 14, 0.33)],
            Some([w * 0.25, h * 0.29, w * 0.75, h * 0.71]),
        ),
        "heart" => {
            let p = Path::new()
                .m(mx, h / 4.0)
                .c((w * 0.708, -h / 3.0), (w * 1.531, h / 4.0), (mx, h))
                .c((-w * 0.531, h / 4.0), (w * 0.292, -h / 3.0), (mx, h / 4.0))
                .z();
            (
                vec![p],
                Some([w / 6.0, h / 4.0, w * 5.0 / 6.0, h * 2.0 / 3.0]),
            )
        }
        "teardrop" => {
            let p = Path::new()
                .m(0.0, my)
                .arc(mx, my, 180.0, 90.0)
                .q((w * 0.75, 0.0), (w, 0.0))
                .q((w, h * 0.25), (w, my))
                .arc(mx, my, 0.0, 180.0)
                .z();
            (vec![p], circle)
        }
        "lightningBolt" => {
            let a = [
                (8472, 0),
                (12860, 6080),
                (11050, 6797),
                (16577, 12007),
                (14767, 12877),
                (21600, 21600),
                (10012, 14915),
                (12222, 13987),
                (5022, 9705),
                (7602, 8382),
                (0, 3890),
            ];
            let p = a.map(|(x, y)| (f64::from(x) / 21_600.0 * w, f64::from(y) / 21_600.0 * h));
            return one(many(&p));
        }
        "sun" => {
            let mut paths = vec![oval(w / 4.0, h / 4.0, mx, my)];
            for i in 0..8 {
                let a = f64::from(i) * 45.0;
                let on = |deg: f64, r: f64| {
                    let t = deg.to_radians();
                    (mx + mx * r * t.cos(), my + my * r * t.sin())
                };
                paths.push(many(&[on(a, 1.0), on(a - 13.0, 0.62), on(a + 13.0, 0.62)]));
            }
            (paths, Some([w * 0.32, h * 0.32, w * 0.68, h * 0.68]))
        }
        "moon" => {
            let x = share(1, 50_000.0, 87_500.0) * w;
            let p = Path::new()
                .m(w, h)
                .c((w * 0.45, h), (0.0, h * 0.776), (0.0, my))
                .c((0.0, h * 0.224), (w * 0.45, 0.0), (w, 0.0))
                .c((x * 1.1, h * 0.2), (x * 1.1, h * 0.8), (w, h))
                .z();
            return one(p);
        }
        "cloud" | "cloudCallout" => {
            let puffs = [
                (0.10, 0.36, 0.30, 0.10),
                (0.30, 0.10, 0.53, 0.07),
                (0.53, 0.07, 0.74, 0.05),
                (0.74, 0.05, 0.90, 0.20),
                (0.90, 0.20, 0.96, 0.42),
                (0.96, 0.42, 0.92, 0.70),
                (0.92, 0.70, 0.70, 0.87),
                (0.70, 0.87, 0.42, 0.93),
                (0.42, 0.93, 0.14, 0.83),
                (0.14, 0.83, 0.04, 0.60),
                (0.04, 0.60, 0.10, 0.36),
            ];
            let mut p = Path::new().m(puffs[0].0 * w, puffs[0].1 * h);
            for (a, b, c, d) in puffs {
                // Each puff bows outwards by a little more than a quarter of its width.
                let (dx, dy) = ((c - a) * w, (d - b) * h);
                let out = (dy * 0.45, -dx * 0.45);
                let from = (a * w, b * h);
                p = p.c(
                    (from.0 + dx * 0.1 + out.0, from.1 + dy * 0.1 + out.1),
                    (from.0 + dx * 0.9 + out.0, from.1 + dy * 0.9 + out.1),
                    (from.0 + dx, from.1 + dy),
                );
            }
            let mut paths = vec![p.z()];
            if name == "cloudCallout" {
                let (x, y) = f.tail(-20_833.0, 62_500.0);
                for (at, size) in [(1.0, 0.03), (0.8, 0.05), (0.62, 0.07)] {
                    let (cx, cy, r) = (mx + (x - mx) * at, my + (y - my) * at, s * size);
                    paths.push(oval(cx - r, cy - r, r * 2.0, r * 2.0));
                }
            }
            (paths, Some([w * 0.14, h * 0.17, w * 0.8, h * 0.79]))
        }
        _ => return None,
    })
}
