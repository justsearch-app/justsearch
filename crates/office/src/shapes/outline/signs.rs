//! Signs of arithmetic, and those on buttons.
use super::pen::{Path, boxed, many, oval};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let s = w.min(h);
    let (mx, my) = (w / 2.0, h / 2.0);
    let one = |p: Path| Some((vec![p], None));
    let share = |i: usize, usual: f64, most: f64| f.share(i, usual, most);
    Some(match name {
        "plus" | "mathPlus" => {
            let (l, t, r, b, x, y) = if name == "plus" {
                let x = share(1, 25_000.0, 50_000.0) * s;
                (0.0, 0.0, w, h, x, x)
            } else {
                let half = share(1, 23_520.0, 73_490.0) * s / 2.0;
                let (l, t) = (w * 0.132_55, h * 0.132_55);
                (l, t, w - l, h - t, mx - half, my - half)
            };
            let p = many(&[
                (l, y),
                (x, y),
                (x, t),
                (w - x, t),
                (w - x, y),
                (r, y),
                (r, h - y),
                (w - x, h - y),
                (w - x, b),
                (x, b),
                (x, h - y),
                (l, h - y),
            ]);
            (vec![p], None)
        }
        "mathMinus" => {
            let half = share(1, 23_520.0, 100_000.0) * h / 2.0;
            return one(boxed(w * 0.132_55, my - half, w * 0.867_45, my + half));
        }
        "mathEqual" => {
            let thick = share(1, 23_520.0, 36_745.0) * h;
            let gap = share(2, 11_760.0, 100_000.0) * h / 2.0;
            let (l, r) = (w * 0.132_55, w * 0.867_45);
            (
                vec![
                    boxed(l, my - gap - thick, r, my - gap),
                    boxed(l, my + gap, r, my + gap + thick),
                ],
                None,
            )
        }
        "mathMultiply" => {
            let half = share(1, 23_520.0, 51_965.0) * s / 2.0;
            let a = h.atan2(w);
            let (dx, dy) = (half * a.sin(), half * a.cos());
            let (x, y) = (w * 0.2, h * 0.2);
            let mid = (half / a.sin().max(0.05), half / a.cos().max(0.05));
            let p = many(&[
                (x - dx, y + dy),
                (x + dx, y - dy),
                (mx, my - mid.1),
                (w - x - dx, y - dy),
                (w - x + dx, y + dy),
                (mx + mid.0, my),
                (w - x + dx, h - y - dy),
                (w - x - dx, h - y + dy),
                (mx, my + mid.1),
                (x + dx, h - y + dy),
                (x - dx, h - y - dy),
                (mx - mid.0, my),
            ]);
            return one(p);
        }
        n if n.starts_with("actionButton") => {
            let u = s * 0.375;
            let at = |x: f64, y: f64| (mx + u * x, my + u * y);
            let dark = |p: Path| p.light(-0.4);
            let face = boxed(0.0, 0.0, w, h);
            let sign = match n {
                "actionButtonBackPrevious" => many(&[at(-1.0, 0.0), at(1.0, -1.0), at(1.0, 1.0)]),
                "actionButtonForwardNext" => many(&[at(1.0, 0.0), at(-1.0, -1.0), at(-1.0, 1.0)]),
                "actionButtonHome" => many(&[
                    at(0.0, -1.0),
                    at(1.0, 0.0),
                    at(0.75, 0.0),
                    at(0.75, 1.0),
                    at(-0.75, 1.0),
                    at(-0.75, 0.0),
                    at(-1.0, 0.0),
                ]),
                "actionButtonInformation" | "actionButtonHelp" => {
                    let (l, t) = at(-1.0, -1.0);
                    oval(l, t, u * 2.0, u * 2.0)
                }
                _ => return Some((vec![face], None)),
            };
            let mut paths = vec![face, dark(sign)];
            if n == "actionButtonInformation" {
                let (l, t) = at(-0.14, -0.72);
                paths.push(oval(l, t, u * 0.28, u * 0.28).light(0.6).unlined());
                let ((a, b), (c, d)) = (at(-0.14, -0.3), at(0.14, 0.7));
                paths.push(boxed(a, b, c, d).light(0.6).unlined());
            }
            (paths, None)
        }
        _ => return None,
    })
}
