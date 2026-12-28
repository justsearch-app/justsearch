//! How much a photo looks like writing: a cheap count that only decides which of many photos
//! is read first. Small marks darker than their surroundings are found in a shrunk picture,
//! and those of like height that stand side by side are counted, along the lines and, for a
//! page photographed sideways, down them. Nothing is recognised and nothing is left out.
use crate::{decide::attempt_key, drawing::Pixels};

/// The longer side of the shrunk picture. Tuned with the values below on 66 photographed pages
/// and 191 photos, then tried on 221 pages in 14 languages and 191 other photos: nine of ten
/// pages count 50 or more, and one photo in five.
const SIDE: usize = 1280;
/// Half the width of the surroundings a point is compared with, and how dark ink is, in
/// hundredths of their brightness.
const AROUND: usize = 12;
const INK: u64 = 85;
/// So many marks side by side are a line.
const LINE: usize = 6;
/// A longer line is counted in parts, so that a pattern's endless row stays bounded.
const LONGEST: usize = 200;
/// The heights of a letter, and the longest mark (joined letters, a word in some writings).
const HEIGHTS: std::ops::RangeInclusive<usize> = 4..=48;
const LONG: usize = 160;
const CELL: usize = 32;

/// A photo with this count or more is taken for a page: about two of three pages have it, not one
/// photo in twenty.
pub const PAGE: u32 = 200;

/// The row that keeps a content's count. Another way of counting needs another name here.
pub fn signs_key(fp: &[u8]) -> Vec<u8> {
    attempt_key(fp, b"signs", b"1", "", "")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Mark {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}
impl Mark {
    fn turned(self) -> Self {
        Self {
            left: self.top,
            top: self.left,
            right: self.bottom,
            bottom: self.right,
        }
    }
    fn height(self) -> usize {
        self.bottom - self.top
    }
}

/// The marks of a grey picture that stand in lines.
pub fn signs(page: &Pixels) -> u32 {
    let (width, height) = (page.width as usize, page.height as usize);
    if width == 0 || height == 0 || page.gray.len() != width.saturating_mul(height) {
        return 0;
    }
    let (gray, width, height) = shrunk(&page.gray, width, height);
    let marks = marks(&gray, width, height);
    let across = in_lines(marks.clone(), width, height);
    let down = in_lines(marks.into_iter().map(Mark::turned).collect(), height, width);
    u32::try_from(across.max(down)).unwrap_or(u32::MAX - 1)
}

fn shrunk(gray: &[u8], width: usize, height: usize) -> (Vec<u8>, usize, usize) {
    let by = width.max(height).div_ceil(SIDE);
    let (w, h) = ((width / by).max(1), (height / by).max(1));
    if by == 1 || width < by || height < by {
        return (gray.to_vec(), width, height);
    }
    let mut out = Vec::with_capacity(w * h);
    let mut sums = vec![0usize; w];
    for rows in gray.chunks_exact(width * by).take(h) {
        sums.fill(0);
        for row in rows.chunks_exact(width) {
            for (sum, points) in sums.iter_mut().zip(row.chunks_exact(by)) {
                *sum += points.iter().map(|p| usize::from(*p)).sum::<usize>();
            }
        }
        out.extend(sums.iter().map(|sum| (sum / (by * by)) as u8));
    }
    (out, w, h)
}

/// The joined runs of ink that could be letters.
fn marks(gray: &[u8], width: usize, height: usize) -> Vec<Mark> {
    // The sum of all points above and left of a corner; at most 1280 by 1280 points of 255.
    let across = width + 1;
    let mut sums = vec![0u64; across * (height + 1)];
    for (y, row) in gray.chunks_exact(width).enumerate() {
        let mut sum = 0;
        for (x, p) in row.iter().enumerate() {
            sum += u64::from(*p);
            sums[(y + 1) * across + x + 1] = sums[y * across + x + 1] + sum;
        }
    }
    let ink = |x: usize, y: usize| {
        let (left, right) = (x.saturating_sub(AROUND), (x + AROUND + 1).min(width));
        let (top, bottom) = (y.saturating_sub(AROUND), (y + AROUND + 1).min(height));
        let sum = sums[bottom * across + right] + sums[top * across + left]
            - sums[top * across + right]
            - sums[bottom * across + left];
        let points = ((right - left) * (bottom - top)) as u64;
        u64::from(gray[y * width + x]) * points * 100 < sum * INK
    };
    let mut parts = Parts::default();
    let (mut above, mut here): (Vec<Run>, Vec<Run>) = (Vec::new(), Vec::new());
    for y in 0..height {
        here.clear();
        let (mut x, mut first) = (0, 0);
        while x < width {
            if !ink(x, y) {
                x += 1;
                continue;
            }
            let left = x;
            while x < width && ink(x, y) {
                x += 1;
            }
            let part = parts.add(left, y, x);
            while above.get(first).is_some_and(|run| run.right < left) {
                first += 1;
            }
            for run in above[first..].iter().take_while(|run| run.left <= x) {
                parts.join(run.part, part);
            }
            here.push(Run {
                left,
                right: x,
                part,
            });
        }
        std::mem::swap(&mut above, &mut here);
    }
    parts.letters()
}

struct Run {
    left: usize,
    right: usize,
    part: usize,
}
/// Runs of ink, joined where they touch.
#[derive(Default)]
struct Parts {
    joined_to: Vec<usize>,
    runs: Vec<(Mark, usize)>,
}
impl Parts {
    fn add(&mut self, left: usize, y: usize, right: usize) -> usize {
        let mark = Mark {
            left,
            top: y,
            right,
            bottom: y + 1,
        };
        self.joined_to.push(self.runs.len());
        self.runs.push((mark, right - left));
        self.runs.len() - 1
    }
    fn root(&mut self, mut part: usize) -> usize {
        while self.joined_to[part] != part {
            self.joined_to[part] = self.joined_to[self.joined_to[part]];
            part = self.joined_to[part];
        }
        part
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.joined_to[a.max(b)] = a.min(b);
    }
    fn letters(mut self) -> Vec<Mark> {
        for part in 0..self.runs.len() {
            let root = self.root(part);
            if root != part {
                let (one, points) = self.runs[part];
                let (whole, all) = &mut self.runs[root];
                whole.left = whole.left.min(one.left);
                whole.top = whole.top.min(one.top);
                whole.right = whole.right.max(one.right);
                whole.bottom = whole.bottom.max(one.bottom);
                *all += points;
            }
        }
        let whole = |(i, _): &(usize, &(Mark, usize))| self.joined_to[*i] == *i;
        let runs = self.runs.iter().enumerate().filter(whole);
        runs.filter(|(_, (mark, points))| {
            let (w, h) = (mark.right - mark.left, mark.height());
            let (short, long) = (w.min(h), w.max(h));
            // Neither a hair, nor a full box, nor a net of thin lines.
            (2..=*HEIGHTS.end()).contains(&short)
                && (*HEIGHTS.start()..=LONG).contains(&long)
                && *points >= 8
                && (15 * w * h..=92 * w * h).contains(&(points * 100))
        })
        .map(|(_, (mark, _))| *mark)
        .collect()
    }
}

/// How many marks stand in lines: each looks for the next one to its right, on its level, of
/// like height and near.
fn in_lines(mut marks: Vec<Mark>, width: usize, height: usize) -> usize {
    marks.sort_unstable();
    let (columns, rows) = (width / CELL + 1, height / CELL + 1);
    let mut cells = vec![Vec::new(); columns * rows];
    for (i, mark) in marks.iter().enumerate() {
        cells[mark.top / CELL * columns + mark.left / CELL].push(i);
    }
    let mut next = vec![None; marks.len()];
    let mut follows = vec![false; marks.len()];
    for (i, mark) in marks.iter().enumerate() {
        let tall = mark.height();
        if !HEIGHTS.contains(&tall) {
            continue;
        }
        let farthest = mark.right + tall + tall / 2;
        let mut nearest = usize::MAX;
        let level = (mark.top / CELL).saturating_sub(1)..=(mark.bottom / CELL).min(rows - 1);
        for row in level {
            for column in mark.right.saturating_sub(4) / CELL..=(farthest / CELL).min(columns - 1) {
                for &other in &cells[row * columns + column] {
                    let o = marks[other];
                    let (high, shared) = (
                        o.height(),
                        mark.bottom
                            .min(o.bottom)
                            .saturating_sub(mark.top.max(o.top)),
                    );
                    if other != i
                        && o.left + 2 >= mark.right
                        && o.left <= farthest
                        && o.left < nearest
                        && high * 5 >= tall * 3
                        && tall * 5 >= high * 3
                        && shared * 5 >= tall.min(high) * 3
                    {
                        nearest = o.left;
                        next[i] = Some(other);
                    }
                }
            }
        }
        if let Some(other) = next[i] {
            follows[other] = true;
        }
    }
    let mut count = 0;
    for first in (0..marks.len()).filter(|i| !follows[*i]) {
        let (mut length, mut at) = (1, first);
        while let Some(other) = next[at].filter(|_| length < LONGEST) {
            at = other;
            length += 1;
        }
        if length >= LINE {
            count += length;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A light page, on it `lines` rows of `letters` little hooks, or marks at random places.
    fn page(width: usize, height: usize, draw: impl Fn(&mut dyn FnMut(usize, usize))) -> Pixels {
        let mut gray = vec![220u8; width * height];
        draw(&mut |x, y| {
            for (dx, dy) in (0..9).map(|i| (0, i)).chain((0..6).map(|i| (i, 8))) {
                for thick in 0..2 {
                    if let Some(p) = gray.get_mut((y + dy) * width + x + dx + thick) {
                        *p = 40;
                    }
                }
            }
        });
        Pixels {
            width: width as u32,
            height: height as u32,
            gray,
            notes: String::new(),
        }
    }
    fn turned(page: &Pixels) -> Pixels {
        let (w, h) = (page.width as usize, page.height as usize);
        let gray = (0..w)
            .flat_map(|x| (0..h).rev().map(move |y| page.gray[y * w + x]))
            .collect();
        Pixels {
            width: page.height,
            height: page.width,
            gray,
            notes: String::new(),
        }
    }

    #[test]
    fn letters_in_lines_count_upright_and_sideways_and_scattered_marks_do_not() {
        let text = page(600, 400, |mark| {
            for line in 0..8 {
                for letter in 0..40 {
                    mark(20 + 13 * letter, 20 + 40 * line);
                }
            }
        });
        assert!(signs(&text) >= 300, "{}", signs(&text));
        assert!(signs(&turned(&text)) >= 300, "{}", signs(&turned(&text)));
        let scattered = page(600, 400, |mark| {
            for i in 0..60 {
                mark(20 + 97 * i % 560, 20 + 61 * i % 360);
            }
        });
        assert!(signs(&scattered) < 50, "{}", signs(&scattered));
        let plain = page(600, 400, |_| {});
        assert_eq!(signs(&plain), 0);
    }

    #[test]
    fn any_size_is_counted_without_an_end() {
        for (w, h) in [
            (0, 0),
            (1, 1),
            (1, 4000),
            (4000, 1),
            (1281, 7),
            (3, 2),
            (2561, 2561),
        ] {
            for value in [0, 128, 255] {
                let gray = vec![value; w * h];
                let page = Pixels {
                    width: w as u32,
                    height: h as u32,
                    gray,
                    notes: String::new(),
                };
                assert_eq!(signs(&page), 0, "{w} {h}");
            }
        }
        let mut wrong = page(8, 8, |_| {});
        wrong.gray.pop();
        assert_eq!(signs(&wrong), 0);
        // Every second point dark: as many small runs as there can be.
        let net = Pixels {
            width: 1280,
            height: 1280,
            gray: (0..1280 * 1280)
                .map(|i| if (i + i / 1280) % 2 == 0 { 0 } else { 255 })
                .collect(),
            notes: String::new(),
        };
        assert!(signs(&net) < u32::MAX);
    }
}
