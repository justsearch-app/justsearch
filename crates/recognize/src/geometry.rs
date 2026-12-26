// Behavior adapted from PaddleX, Copyright (c) 2024 PaddlePaddle Authors.
// Licensed under Apache-2.0; see ../LICENSE-PADDLEX.
use std::f32::consts::PI;
pub(crate) type Point = [f32; 2];
pub(crate) type Quad = [Point; 4];
fn cross(a: Point, b: Point, c: Point) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn hull(points: &[Point]) -> Vec<Point> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let mut result = Vec::new();
    for &point in &p {
        while result.len() >= 2
            && cross(result[result.len() - 2], result[result.len() - 1], point) <= 0.
        {
            result.pop();
        }
        result.push(point);
    }
    let lower = result.len();
    for &point in p.iter().rev().skip(1) {
        while result.len() > lower
            && cross(result[result.len() - 2], result[result.len() - 1], point) <= 0.
        {
            result.pop();
        }
        result.push(point);
    }
    result.pop();
    result
}
/// Minimum rectangle of the convex hull, with Paddle's TL,TR,BR,BL convention.
pub(crate) fn mini_box(points: &[Point]) -> Result<(Quad, f32), String> {
    let h = hull(points);
    if h.is_empty() {
        return Err("minimum contour rectangle has no points".into());
    }
    if h.len() == 1 {
        // An isolated detector pixel has no area; the caller's side threshold rejects it.
        return Ok(([[0.; 2]; 4], 0.));
    }
    let mut best = f32::INFINITY;
    let mut rect = [[0.; 2]; 4];
    let mut side = 0.;
    for i in 0..h.len() {
        let dx = h[(i + 1) % h.len()][0] - h[i][0];
        let dy = h[(i + 1) % h.len()][1] - h[i][1];
        let length = dx.hypot(dy);
        if !length.is_finite() || length == 0. {
            return Err(
                "convex hull has a nonfinite or zero-length edge after deduplication".into(),
            );
        }
        let u = [dx / length, dy / length];
        let v = [-u[1], u[0]];
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for &p in &h {
            let t = [p[0] * u[0] + p[1] * u[1], p[0] * v[0] + p[1] * v[1]];
            for d in 0..2 {
                lo[d] = lo[d].min(t[d]);
                hi[d] = hi[d].max(t[d]);
            }
        }
        let area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
        if area <= best {
            best = area;
            side = (hi[0] - lo[0]).min(hi[1] - lo[1]);
            for (j, (x, y)) in [
                (lo[0], lo[1]),
                (hi[0], lo[1]),
                (hi[0], hi[1]),
                (lo[0], hi[1]),
            ]
            .into_iter()
            .enumerate()
            {
                rect[j] = [x * u[0] + y * v[0], x * u[1] + y * v[1]];
            }
        }
    }
    rect.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (a, d) = if rect[1][1] > rect[0][1] {
        (0, 1)
    } else {
        (1, 0)
    };
    let (b, c) = if rect[3][1] > rect[2][1] {
        (2, 3)
    } else {
        (3, 2)
    };
    Ok(([rect[a], rect[b], rect[c], rect[d]], side))
}

// Suzuki's border-following scan, RETR_LIST semantics (including holes); the labels
// need only distinguish unseen/positive/negative borders because no hierarchy is kept.
fn contours(values: &[f32], width: usize, height: usize) -> Result<Vec<Vec<Point>>, String> {
    let stride = width + 2;
    let mut mask = vec![0i8; stride * (height + 2)];
    for y in 0..height {
        for x in 0..width {
            mask[(y + 1) * stride + x + 1] = i8::from(values[y * width + x] > 0.3);
        }
    }
    let dirs = [
        (1isize, 0isize),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let at = |x: usize, y: usize, d: usize| -> (usize, usize) {
        (
            (x as isize + dirs[d].0) as usize,
            (y as isize + dirs[d].1) as usize,
        )
    };
    let mut result = std::collections::VecDeque::new();
    for y in 1..=height {
        for x in 1..=width {
            let cell = mask[y * stride + x];
            let back = if cell == 1 && mask[y * stride + x - 1] == 0 {
                4
            } else if cell >= 1 && mask[y * stride + x + 1] == 0 {
                0
            } else {
                continue;
            };
            let first = (0..8)
                .map(|k| at(x, y, (back + k) % 8))
                .find(|&(a, b)| mask[b * stride + a] != 0);
            let Some(first) = first else {
                mask[y * stride + x] = -2;
                if result.len() == 3000 {
                    result.pop_front();
                }
                result.push_back(vec![[(x - 1) as f32, (y - 1) as f32]]);
                continue;
            };
            let mut previous = first;
            let mut current = (x, y);
            let mut contour = Vec::new();
            loop {
                let delta = (
                    previous.0 as isize - current.0 as isize,
                    previous.1 as isize - current.1 as isize,
                );
                let start = dirs.iter().position(|&d| d == delta).ok_or_else(|| {
                    format!(
                        "contour previous point {previous:?} is not adjacent to current point {current:?}"
                    )
                })?;
                let mut east = false;
                let mut next = None;
                for k in 1..=8 {
                    let d = (start + 8 - k) % 8;
                    let p = at(current.0, current.1, d);
                    if mask[p.1 * stride + p.0] != 0 {
                        next = Some(p);
                        break;
                    }
                    if d == 0 {
                        east = true;
                    }
                }
                let next = next.ok_or_else(|| {
                    format!(
                        "contour point {current:?} has no neighbour after the border walk started"
                    )
                })?;
                let pos = current.1 * stride + current.0;
                if east {
                    mask[pos] = -2;
                } else if mask[pos] == 1 {
                    mask[pos] = 2;
                }
                let point = [(current.0 - 1) as f32, (current.1 - 1) as f32];
                // CHAIN_APPROX_SIMPLE: discard interior points on the same segment.
                if contour.len() >= 2
                    && cross(
                        contour[contour.len() - 2],
                        contour[contour.len() - 1],
                        point,
                    ) == 0.
                {
                    contour.pop();
                }
                contour.push(point);
                if next == (x, y) && current == first {
                    break;
                }
                previous = current;
                current = next;
            }
            if result.len() == 3000 {
                result.pop_front();
            }
            result.push_back(contour);
        }
    }
    Ok(result.into_iter().rev().collect())
}

fn score(pred: &[f32], width: usize, height: usize, q: &Quad) -> Result<f32, String> {
    let mut p = q.map(|p| [p[0] as i32, p[1] as i32]);
    let [a, b, c, d] = p;
    let xmin = a[0]
        .min(b[0])
        .min(c[0])
        .min(d[0])
        .clamp(0, width as i32 - 1);
    let xmax = a[0]
        .max(b[0])
        .max(c[0])
        .max(d[0])
        .clamp(0, width as i32 - 1);
    let ymin = a[1]
        .min(b[1])
        .min(c[1])
        .min(d[1])
        .clamp(0, height as i32 - 1);
    let ymax = a[1]
        .max(b[1])
        .max(c[1])
        .max(d[1])
        .clamp(0, height as i32 - 1);
    let mw = (xmax - xmin + 1) as usize;
    let mh = (ymax - ymin + 1) as usize;
    let mut mask = vec![false; mw * mh];
    for point in &mut p {
        point[0] -= xmin;
        point[1] -= ymin;
    }
    // Rasterise the polygon interior and its integer Bresenham boundary, as fillPoly does.
    for y in 0..mh {
        let fy = y as f32;
        let mut cuts = Vec::new();
        for i in 0..4 {
            let a = p[i];
            let b = p[(i + 1) % 4];
            if (a[1] as f32 <= fy && b[1] as f32 > fy) || (b[1] as f32 <= fy && a[1] as f32 > fy) {
                cuts.push(
                    a[0] as f32 + (fy - a[1] as f32) * (b[0] - a[0]) as f32 / (b[1] - a[1]) as f32,
                );
            }
        }
        cuts.sort_by(f32::total_cmp);
        if cuts.len() >= 2 {
            let lo = cuts[0].ceil().max(0.) as usize;
            let hi = cuts[cuts.len() - 1].floor().min(mw as f32 - 1.) as usize;
            for x in lo..=hi {
                mask[y * mw + x] = true;
            }
        }
    }
    for i in 0..4 {
        let [mut x, mut y] = p[i];
        let [ex, ey] = p[(i + 1) % 4];
        let dx = (ex - x).abs();
        let dy = -(ey - y).abs();
        let sx = if x < ex { 1 } else { -1 };
        let sy = if y < ey { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            if x >= 0 && y >= 0 && (x as usize) < mw && (y as usize) < mh {
                mask[y as usize * mw + x as usize] = true;
            }
            if x == ex && y == ey {
                break;
            }
            let e = 2 * err;
            if e >= dy {
                err += dy;
                x += sx;
            }
            if e <= dx {
                err += dx;
                y += sy;
            }
        }
    }
    let mut sum = 0f64;
    let mut count = 0;
    for y in 0..mh {
        for x in 0..mw {
            if mask[y * mw + x] {
                sum += pred[(y + ymin as usize) * width + x + xmin as usize] as f64;
                count += 1;
            }
        }
    }
    if count == 0 {
        return Err("positive-area contour rectangle covers no detector pixels".into());
    }
    Ok((sum / count as f64) as f32)
}

fn expand(q: &Quad) -> Result<Vec<Point>, String> {
    let area = (0..4)
        .map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1])
        .sum::<f32>()
        .abs()
        / 2.;
    let length = (0..4)
        .map(|i| (q[i][0] - q[(i + 1) % 4][0]).hypot(q[i][1] - q[(i + 1) % 4][1]))
        .sum::<f32>();
    let distance = area * 1.5 / length;
    if !distance.is_finite() || distance <= 0. {
        return Err(
            "positive-area contour rectangle has a nonpositive or nonfinite expansion distance"
                .into(),
        );
    }
    let p = q.map(|p| [p[0].trunc(), p[1].trunc()]);
    let mut normals = [[0.; 2]; 4];
    for i in 0..4 {
        let dx = p[(i + 1) % 4][0] - p[i][0];
        let dy = p[(i + 1) % 4][1] - p[i][1];
        let len = dx.hypot(dy);
        if len == 0. {
            return Err(
                "positive-area contour rectangle has a zero-length edge after truncation".into(),
            );
        }
        normals[i] = [dy / len, -dx / len];
    }
    let steps = PI / (1. - 0.25f32.min(distance * 0.25) / distance).acos();
    let per_radian = steps / (2. * PI);
    let mut out = Vec::new();
    for i in 0..4 {
        let prev = normals[(i + 3) % 4];
        let next = normals[i];
        let angle =
            (prev[0] * next[1] - prev[1] * next[0]).atan2(prev[0] * next[0] + prev[1] * next[1]);
        let n = (per_radian * angle.abs()).round().max(1.) as usize;
        let step = angle.signum() * 2. * PI / steps;
        for j in 0..n {
            let a = step * j as f32;
            let nx = prev[0] * a.cos() - prev[1] * a.sin();
            let ny = prev[0] * a.sin() + prev[1] * a.cos();
            out.push([
                (p[i][0] + distance * nx).round(),
                (p[i][1] + distance * ny).round(),
            ]);
        }
        out.push([
            (p[i][0] + distance * next[0]).round(),
            (p[i][1] + distance * next[1]).round(),
        ]);
    }
    Ok(out)
}

pub(crate) fn boxes(
    pred: &[f32],
    width: usize,
    height: usize,
    dest_width: usize,
    dest_height: usize,
) -> Result<Vec<Quad>, String> {
    let mut result = Vec::new();
    for contour in contours(pred, width, height)?.iter().take(3000) {
        let (q, side) = mini_box(contour)?;
        if side < 3. || score(pred, width, height, &q)? < 0.6 {
            continue;
        }
        let (mut q, side) = mini_box(&expand(&q)?)?;
        if side < 5. {
            continue;
        }
        for p in &mut q {
            p[0] = (p[0] * dest_width as f32 / width as f32)
                .round_ties_even()
                .clamp(0., dest_width as f32);
            p[1] = (p[1] * dest_height as f32 / height as f32)
                .round_ties_even()
                .clamp(0., dest_height as f32);
        }
        // TextDetPredictor clips to valid pixel centres and removes degenerate boxes.
        for p in &mut q {
            p[0] = p[0].clamp(0., (dest_width - 1) as f32);
            p[1] = p[1].clamp(0., (dest_height - 1) as f32);
        }
        if (q[0][0] - q[1][0]).hypot(q[0][1] - q[1][1]) <= 3.
            || (q[0][0] - q[3][0]).hypot(q[0][1] - q[3][1]) <= 3.
        {
            continue;
        }
        result.push(q);
    }
    Ok(result)
}
pub(crate) fn sort_boxes(boxes: &mut [Quad]) {
    boxes.sort_by(|a, b| {
        a[0][1]
            .total_cmp(&b[0][1])
            .then(a[0][0].total_cmp(&b[0][0]))
    });
    for i in 0..boxes.len().saturating_sub(1) {
        for j in (0..=i).rev() {
            if (boxes[j + 1][0][1] - boxes[j][0][1]).abs() < 10.
                && boxes[j + 1][0][0] < boxes[j][0][0]
            {
                boxes.swap(j, j + 1);
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contour_finds_outer_and_hole() -> Result<(), String> {
        let mut pred = vec![0.; 400];
        for y in 2..18 {
            for x in 2..18 {
                pred[y * 20 + x] = 1.;
            }
        }
        for y in 6..14 {
            for x in 6..14 {
                pred[y * 20 + x] = 0.;
            }
        }
        let found = contours(&pred, 20, 20)?;
        assert_eq!(found.len(), 2);
        let (_, hole) = mini_box(&found[0])?;
        let (_, outer) = mini_box(&found[1])?;
        assert_eq!((hole, outer), (9., 15.));
        Ok(())
    }
    #[test]
    fn rectangle_and_order() {
        let a = [[2., 3.], [20., 3.], [20., 8.], [2., 8.]];
        assert_eq!(mini_box(&a), Ok((a, 5.)));
        let mut q = [[[40., 5.], [50., 5.], [50., 8.], [40., 8.]], a];
        sort_boxes(&mut q);
        assert_eq!(q[0], a);
    }
}
