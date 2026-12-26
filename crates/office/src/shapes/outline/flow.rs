//! The forms of a flow chart that are no simple ones.
use super::pen::{Path, boxed, many, oval, round};
use super::{Frame, Known};

pub fn known(name: &str, f: &Frame<'_>) -> Known {
    let Frame { w, h, .. } = *f;
    let (mx, my) = (w / 2.0, h / 2.0);
    let inset = |r: f64| f.inset(r);
    let circle = f.circle();
    Some(match name {
        "flowChartTerminator" => {
            let r = (h / 2.0).min(w / 2.0);
            (vec![round(0.0, 0.0, w, h, [r; 4])], inset(r))
        }
        "flowChartPredefinedProcess" => {
            let lines = Path::open()
                .m(w / 8.0, 0.0)
                .l(w / 8.0, h)
                .m(w * 0.875, 0.0)
                .l(w * 0.875, h);
            (
                vec![boxed(0.0, 0.0, w, h), lines],
                Some([w / 8.0, 0.0, w * 0.875, h]),
            )
        }
        "flowChartInternalStorage" => {
            let lines = Path::open()
                .m(w / 8.0, 0.0)
                .l(w / 8.0, h)
                .m(0.0, h / 8.0)
                .l(w, h / 8.0);
            (
                vec![boxed(0.0, 0.0, w, h), lines],
                Some([w / 8.0, h / 8.0, w, h]),
            )
        }
        "flowChartDocument" => {
            let p = Path::new()
                .m(0.0, 0.0)
                .l(w, 0.0)
                .l(w, h * 0.802)
                .c((mx, h * 0.802), (mx, h * 1.11), (0.0, h * 0.934))
                .z();
            (vec![p], Some([0.0, 0.0, w, h * 0.8]))
        }
        "flowChartDelay" => {
            let p = Path::new()
                .m(0.0, 0.0)
                .l(mx, 0.0)
                .arc(mx, my, 270.0, 180.0)
                .l(0.0, h)
                .z();
            (vec![p], Some([0.0, h * 0.15, w * 0.85, h * 0.85]))
        }
        "flowChartOffpageConnector" => (
            vec![many(&[
                (0.0, 0.0),
                (w, 0.0),
                (w, h * 0.8),
                (mx, h),
                (0.0, h * 0.8),
            ])],
            Some([0.0, 0.0, w, h * 0.8]),
        ),
        "flowChartPunchedCard" => (
            vec![many(&[
                (0.0, h / 5.0),
                (w / 5.0, 0.0),
                (w, 0.0),
                (w, h),
                (0.0, h),
            ])],
            Some([0.0, h / 5.0, w, h]),
        ),
        "flowChartOnlineStorage" => {
            let p = Path::new()
                .m(w / 6.0, 0.0)
                .l(w, 0.0)
                .arc(w / 6.0, my, 270.0, -180.0)
                .l(w / 6.0, h)
                .arc(w / 6.0, my, 90.0, 180.0)
                .z();
            (vec![p], Some([w / 6.0, 0.0, w * 5.0 / 6.0, h]))
        }
        "flowChartSummingJunction" | "flowChartOr" => {
            let (i, j) = (w * 0.146_45, h * 0.146_45);
            let lines = if name == "flowChartOr" {
                Path::open().m(mx, 0.0).l(mx, h).m(0.0, my).l(w, my)
            } else {
                Path::open().m(i, j).l(w - i, h - j).m(w - i, j).l(i, h - j)
            };
            (vec![oval(0.0, 0.0, w, h), lines], circle)
        }
        _ => return None,
    })
}
