//! Lines that show where the points of a series go.
use super::super::tree::Node;
use super::data::{num, val};

type Point = (f64, f64);

/// What fits the points best as a sum of powers up to this one, over x from -1 to 1.
fn powers(all: &[Point], order: usize) -> Option<Vec<f64>> {
    let n = order + 1;
    let mut rows = vec![vec![0.0; n + 1]; n];
    for (x, y) in all {
        for (i, row) in rows.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                let by = if j == n { *y } else { x.powi(j as i32) };
                *cell += x.powi(i as i32) * by;
            }
        }
    }
    for i in 0..n {
        let best = (i..n).max_by(|a, b| rows[*a][i].abs().total_cmp(&rows[*b][i].abs()))?;
        rows.swap(i, best);
        let lead = rows[i].clone();
        if lead[i].abs() < 1e-12 {
            return None;
        }
        for (k, row) in rows.iter_mut().enumerate().filter(|(k, _)| *k != i) {
            let _ = k;
            let by = row[i] / lead[i];
            for (cell, l) in row.iter_mut().zip(&lead) {
                *cell -= by * l;
            }
        }
    }
    Some(rows.iter().enumerate().map(|(i, r)| r[n] / r[i]).collect())
}

/// The points of the line one of these asks for; none for a kind not known.
pub fn trend(node: &Node, all: &[Point]) -> Vec<Point> {
    let kind = val(node, "trendlineType").unwrap_or("linear");
    if kind == "movingAvg" {
        let n = num(node, "period").unwrap_or(2.0).clamp(2.0, 1000.0) as usize;
        let mean = |w: &[Point]| {
            w.last()
                .map(|l| (l.0, w.iter().map(|p| p.1 / n as f64).sum()))
        };
        return all.windows(n).filter_map(mean).collect();
    }
    let (exp, log, power) = (kind == "exp", kind == "log", kind == "power");
    let order = match kind {
        "linear" | "exp" | "log" | "power" => 1,
        "poly" => num(node, "order").unwrap_or(2.0).clamp(1.0, 6.0) as usize,
        _ => return Vec::new(),
    };
    let bent = |x: f64| if log || power { x.ln() } else { x };
    let known: Vec<Point> = all
        .iter()
        .map(|(x, y)| (bent(*x), if exp || power { y.ln() } else { *y }))
        .filter(|p| p.0.is_finite() && p.1.is_finite())
        .collect();
    let ends = |all: &[Point]| {
        let of = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
            (a.0.min(p.0), a.1.max(p.0))
        });
        (of.1 > of.0).then_some(of)
    };
    let (Some((low, high)), Some((from, to))) = (ends(&known), ends(all)) else {
        return Vec::new();
    };
    let share = |x: f64| (x - low) / (high - low) * 2.0 - 1.0;
    let known: Vec<Point> = known.into_iter().map(|p| (share(p.0), p.1)).collect();
    let Some(by) = powers(&known, order) else {
        return Vec::new();
    };
    let more = |k| num(node, k).unwrap_or(0.0).clamp(0.0, (to - from) * 10.0);
    let (from, to) = (from - more("backward"), to + more("forward"));
    let steps = if kind == "linear" { 1 } else { 48 };
    (0..=steps)
        .map(|i| from + (to - from) * f64::from(i) / f64::from(steps))
        .map(|x| {
            let at = share(bent(x));
            let y = by.iter().rev().fold(0.0, |sum, b| sum * at + b);
            (x, if exp || power { y.exp() } else { y })
        })
        .filter(|p| p.1.is_finite())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trend_follows_points_that_lie_on_it() {
        let read = |inner: &str| {
            Node::read(&format!("<t>{inner}</t>"), &crate::Limits::default()).unwrap_or_default()
        };
        let of = |kind: &str, f: &dyn Fn(f64) -> f64| {
            let all: Vec<Point> = (1..=9).map(|x| (f64::from(x), f(f64::from(x)))).collect();
            let line = trend(
                &read(&format!(
                    "<trendlineType val=\"{kind}\"/><order val=\"3\"/>"
                )),
                &all,
            );
            assert!(line.len() > 1, "{kind}");
            line.iter()
                .all(|p| (p.1 - f(p.0)).abs() < 1e-6 * (1.0 + p.1.abs()))
        };
        assert!(of("linear", &|x| 3.0 - 2.0 * x));
        assert!(of("exp", &|x| 5.0 * (0.4 * x).exp()));
        assert!(of("log", &|x| 1.0 + 2.0 * x.ln()));
        assert!(of("power", &|x| 2.0 * x.powf(1.5)));
        assert!(of("poly", &|x| x.powi(3) - 4.0 * x));
        let mean = trend(
            &read("<trendlineType val=\"movingAvg\"/><period val=\"2\"/>"),
            &[(1.0, 2.0), (2.0, 4.0)],
        );
        assert_eq!(mean, [(2.0, 3.0)]);
        assert!(trend(&read(""), &[(1.0, 2.0), (1.0, 4.0)]).is_empty());
    }
}
