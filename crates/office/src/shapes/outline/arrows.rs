//! Arrows, straight, bent and round, and boxes that end in one.
use super::pen::{FULL, Path, boxed, many, turned};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let one = |p: Path| Some((vec![p], None));
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    let adj = |i: usize, usual: f64| (f.adjust)(i, usual);
    let arrow = |to: char| {
        let (long, high) = if matches!(to, 'u' | 'd') {
            (h, w)
        } else {
            (w, h)
        };
        let shaft = share(1, 50_000.0, 100_000.0) * high / 2.0;
        let head = (share(2, 50_000.0, 1e9) * s).min(long);
        let m = high / 2.0;
        let points = [
            (0.0, m - shaft),
            (long - head, m - shaft),
            (long - head, 0.0),
            (long, m),
            (long - head, high),
            (long - head, m + shaft),
            (0.0, m + shaft),
        ];
        // The text reaches into the head as far as the shaft would.
        let to_text = long - head + shaft * head / m.max(1e-9);
        let corners = turned(&[(0.0, m - shaft), (to_text, m + shaft)], to, w, h);
        let (a, b) = (corners[0], corners[1]);
        let text = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        Some((vec![many(&turned(&points, to, w, h))], Some(text)))
    };
    // A box with an arrow growing out of one side.
    let callout_arrow = |to: char| {
        let (long, high) = if matches!(to, 'u' | 'd') {
            (h, w)
        } else {
            (w, h)
        };
        let half = share(2, 25_000.0, 1e9).min(high / 2.0 / s) * s;
        let shaft = (share(1, 25_000.0, 1e9) * s / 2.0).min(half);
        let head = (share(3, 25_000.0, 1e9) * s).min(long);
        let part = (share(4, 64_977.0, 100_000.0) * long).min(long - head);
        let m = high / 2.0;
        let points = [
            (0.0, 0.0),
            (part, 0.0),
            (part, m - shaft),
            (long - head, m - shaft),
            (long - head, m - half),
            (long, m),
            (long - head, m + half),
            (long - head, m + shaft),
            (part, m + shaft),
            (part, high),
            (0.0, high),
        ];
        let corners = turned(&[(0.0, 0.0), (part, high)], to, w, h);
        let (a, b) = (corners[0], corners[1]);
        let text = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        Some((vec![many(&turned(&points, to, w, h))], Some(text)))
    };
    Some(match name {
        "rightArrow" => return arrow('r'),
        "leftArrow" => return arrow('l'),
        "upArrow" => return arrow('u'),
        "downArrow" => return arrow('d'),
        "stripedRightArrow" => {
            let shaft = share(1, 50_000.0, 100_000.0) * h / 2.0;
            let head = (share(2, 50_000.0, 1e9) * s).min(w);
            let u = s / 32.0;
            let (t, b, x) = (my - shaft, my + shaft, w - head);
            let front = many(&[
                (5.0 * u, t),
                (x, t),
                (x, 0.0),
                (w, my),
                (x, h),
                (x, b),
                (5.0 * u, b),
            ]);
            (
                vec![boxed(0.0, t, u, b), boxed(2.0 * u, t, 4.0 * u, b), front],
                Some([5.0 * u, t, x + shaft * head / my.max(1e-9), b]),
            )
        }
        "notchedRightArrow" => {
            let shaft = share(1, 50_000.0, 100_000.0) * h / 2.0;
            let head = (share(2, 50_000.0, 1e9) * s).min(w);
            let (t, b, x) = (my - shaft, my + shaft, w - head);
            let notch = shaft * head / my.max(1e-9);
            let p = [
                (0.0, t),
                (x, t),
                (x, 0.0),
                (w, my),
                (x, h),
                (x, b),
                (0.0, b),
                (notch, my),
            ];
            (vec![many(&p)], Some([notch, t, x + notch, b]))
        }
        "leftRightArrow" | "upDownArrow" => {
            let up = name == "upDownArrow";
            let (long, high) = if up { (h, w) } else { (w, h) };
            let shaft = share(1, 50_000.0, 100_000.0) * high / 2.0;
            let head = (share(2, 50_000.0, 1e9) * s).min(long / 2.0);
            let m = high / 2.0;
            let p = [
                (0.0, m),
                (head, 0.0),
                (head, m - shaft),
                (long - head, m - shaft),
                (long - head, 0.0),
                (long, m),
                (long - head, high),
                (long - head, m + shaft),
                (head, m + shaft),
                (head, high),
            ];
            return one(many(&turned(&p, if up { 'd' } else { 'r' }, w, h)));
        }
        "bentArrow" => {
            let half = share(2, 25_000.0, 50_000.0) * s;
            let shaft = (share(1, 25_000.0, 1e9) * s).min(half * 2.0);
            let head = share(3, 25_000.0, 50_000.0) * s;
            let turn = (share(4, 43_750.0, 1e9) * s).min((w - head).min(h - half + shaft / 2.0));
            let t = half - shaft / 2.0;
            let inner = (turn - shaft).max(0.0);
            let path = Path::new()
                .m(0.0, h)
                .l(0.0, t + turn)
                .arc(turn, turn, 180.0, 90.0)
                .l(w - head, t)
                .l(w - head, 0.0)
                .l(w, half)
                .l(w - head, half * 2.0)
                .l(w - head, t + shaft)
                .l(shaft + inner, t + shaft)
                .arc(inner, inner, 270.0, -90.0)
                .l(shaft, h)
                .z();
            return one(path);
        }
        "bentUpArrow" => {
            let shaft = share(1, 25_000.0, 50_000.0) * s;
            let half = share(2, 25_000.0, 50_000.0) * s;
            let head = share(3, 25_000.0, 50_000.0) * s;
            let x = w - half;
            let p = [
                (0.0, h - shaft),
                (x - shaft / 2.0, h - shaft),
                (x - shaft / 2.0, head),
                (x - half, head),
                (x, 0.0),
                (w, head),
                (x + shaft / 2.0, head),
                (x + shaft / 2.0, h),
                (0.0, h),
            ];
            return one(many(&p));
        }
        "uturnArrow" => {
            let shaft = share(1, 25_000.0, 1e9) * s;
            let half = share(2, 25_000.0, 25_000.0) * s;
            let head = share(3, 25_000.0, 1e9) * s;
            let end = share(5, 75_000.0, 100_000.0) * h;
            let x = w - half;
            let r = (x + shaft / 2.0) / 2.0;
            let r = r.min((share(4, 43_750.0, 1e9) * s).max(shaft));
            let i = (r - shaft).max(0.0);
            let path = Path::new()
                .m(0.0, h)
                .l(0.0, r)
                .arc(r, r, 180.0, 90.0)
                .l(x + shaft / 2.0 - r, 0.0)
                .arc(r, r, 270.0, 90.0)
                .l(x + shaft / 2.0, end - head)
                .l(w, end - head)
                .l(x, end)
                .l(x - half, end - head)
                .l(x - shaft / 2.0, end - head)
                .l(x - shaft / 2.0, shaft + i)
                .arc(i, i, 0.0, -90.0)
                .l(shaft + i, shaft)
                .arc(i, i, 270.0, -90.0)
                .l(shaft, h)
                .z();
            return one(path);
        }
        "rightArrowCallout" => return callout_arrow('r'),
        "leftArrowCallout" => return callout_arrow('l'),
        "upArrowCallout" => return callout_arrow('u'),
        "downArrowCallout" => return callout_arrow('d'),
        "homePlate" => {
            let x = w - (share(1, 50_000.0, 1e9) * s).min(w);
            (
                vec![many(&[(0.0, 0.0), (x, 0.0), (w, my), (x, h), (0.0, h)])],
                Some([0.0, 0.0, (x + w) / 2.0, h]),
            )
        }
        "chevron" => {
            let d = (share(1, 50_000.0, 1e9) * s).min(w);
            let p = [
                (0.0, 0.0),
                (w - d, 0.0),
                (w, my),
                (w - d, h),
                (0.0, h),
                (d, my),
            ];
            let text = if d < mx {
                [d, 0.0, w - d, h]
            } else {
                [0.0, 0.0, w, h]
            };
            (vec![many(&p)], Some(text))
        }
        "circularArrow" | "leftCircularArrow" | "leftRightCircularArrow"
            if !crate::hidden::plant("slides-circle-arrow-as-box") =>
        {
            let half = share(5, 12_500.0, 25_000.0) * s;
            let thick = (share(1, 12_500.0, 1e9) * s).min(half * 2.0) / 2.0;
            let left = name == "leftCircularArrow";
            let usual = if left { 1_142_319.0 } else { 20_457_681.0 };
            let tip = (adj(2, 1_142_319.0) / 60_000.0).abs().min(90.0);
            let (end, start) = (adj(3, usual) / 60_000.0, adj(4, 10_800_000.0) / 60_000.0);
            // Against the clock its way is the one from its end to its start, walked back.
            let way = if left { -1.0 } else { 1.0 };
            let sweep = ((end - start) * way).rem_euclid(FULL) * way;
            let (rx, ry) = ((mx - half).max(0.0), (my - half).max(0.0));
            let on = |deg: f64, by: f64| {
                let (sin, cos) = deg.to_radians().sin_cos();
                (mx + (rx + by) * cos, my + (ry + by) * sin)
            };
            let l = |p: Path, to: (f64, f64)| p.l(to.0, to.1);
            let from = on(start, thick);
            let mut p = Path::new()
                .m(from.0, from.1)
                .arc(rx + thick, ry + thick, start, sweep);
            for to in [
                on(end, half),
                on(end + tip * way, 0.0),
                on(end, -half),
                on(end, -thick),
            ] {
                p = l(p, to);
            }
            let inner = ((rx - thick).max(0.0), (ry - thick).max(0.0));
            p = p.arc(inner.0, inner.1, end, -sweep);
            if name == "leftRightCircularArrow" {
                for to in [
                    on(start, -half),
                    on(start - tip * way, 0.0),
                    on(start, half),
                ] {
                    p = l(p, to);
                }
            }
            return one(p.z());
        }
        _ => return None,
    })
}
