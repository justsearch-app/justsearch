//! A picture as a decoder leaves it, made into what is played: upright, of one size, in the colours
//! a JPEG has. Only sums, no system: tested anywhere.
use super::POINTS;

/// How the bytes of a picture lie: see `jsr_sys::media::Shape`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub layout: Layout,
    pub height: u32,
    pub stride: i32,
    pub x: u32,
    pub y: u32,
    pub wide: u32,
    pub high: u32,
    pub aspect: (u32, u32),
    /// Clockwise, in degrees, until it stands upright.
    pub turn: u32,
    /// How much red and blue there is in its brightness.
    pub shares: (f32, f32),
    /// Whether black is 0 and white 255, not 16 and 235.
    pub full: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Brightness, then blue and red in turn at half the size, a byte each.
    Nv12,
    /// The same with two bytes each, of which the second one counts.
    P010,
    /// Blue, green, red and nothing.
    Rgb32,
}

pub const TV: (f32, f32) = (0.299, 0.114);
pub const HD: (f32, f32) = (0.2126, 0.0722);
pub const HDR: (f32, f32) = (0.2627, 0.0593);

/// No side is longer.
const LONG: u32 = 8192;

/// The size it is played in: upright, with square points, at most `POINTS`, even both ways.
pub fn size(shape: &Shape) -> (u32, u32) {
    let (across, down) = shape.aspect;
    let aspect = if across == 0 || down == 0 {
        1.
    } else {
        (f64::from(across) / f64::from(down)).clamp(0.05, 20.)
    };
    let (mut w, mut h) = (f64::from(shape.wide) * aspect, f64::from(shape.high));
    if matches!(shape.turn, 90 | 270) {
        (w, h) = (h, w);
    }
    let less = (POINTS as f64 / (w * h).max(1.)).sqrt().min(1.);
    let even = |v: f64| ((v * less / 2.) as u32 * 2).max(2);
    // Only a strip can still be too long, or too large when it is made two points thick.
    let (w, h) = (even(w).min(LONG), even(h).min(LONG));
    (w, h.min((POINTS / u64::from(w)) as u32 / 2 * 2))
}

/// One kind of value of a picture: the first one, and how far it is to the next point and row.
struct Plane<'a> {
    bytes: &'a [u8],
    first: usize,
    step: usize,
    row: usize,
    wide: usize,
    high: usize,
}
impl Plane<'_> {
    fn fits(&self) -> Option<()> {
        let (right, below) = (self.wide.checked_sub(1)?, self.high.checked_sub(1)?);
        let across = right.checked_mul(self.step)?;
        let last = below.checked_mul(self.row)?.checked_add(self.first)?;
        (across < self.row && last.checked_add(across)? < self.bytes.len()).then_some(())
    }

    /// In another size, each point the mean of what lies under it. It has to fit.
    fn scaled(&self, w: usize, h: usize) -> Vec<u8> {
        let row = |y: usize| &self.bytes[self.first + y * self.row..];
        let across = |y: usize, out: &mut Vec<u8>| match self.step {
            1 => out.extend(&row(y)[..self.wide]),
            step => out.extend(row(y).iter().step_by(step).take(self.wide)),
        };
        let mut all = Vec::with_capacity(w * self.high.max(h));
        if w == self.wide {
            (0..self.high).for_each(|y| across(y, &mut all));
        } else {
            let columns = means(self.wide, w);
            let mut line = Vec::with_capacity(self.wide);
            for y in 0..self.high {
                line.clear();
                across(y, &mut line);
                all.extend(columns.iter().map(|(from, parts)| {
                    let sum: u32 = line[*from..]
                        .iter()
                        .zip(parts)
                        .map(|(v, part)| u32::from(*v) * part)
                        .sum();
                    ((sum + WHOLE / 2) / WHOLE) as u8
                }));
            }
        }
        if h == self.high {
            return all;
        }
        let mut out = Vec::with_capacity(w * h);
        let mut sums = vec![0u32; w];
        for (from, parts) in means(self.high, h) {
            sums.fill(WHOLE / 2);
            for (y, part) in (from..).zip(&parts) {
                for (sum, v) in sums.iter_mut().zip(&all[y * w..][..w]) {
                    *sum += u32::from(*v) * part;
                }
            }
            out.extend(sums.iter().map(|sum| (sum / WHOLE) as u8));
        }
        out
    }
}

const WHOLE: u32 = 1 << 12;

/// For each of `to` points the first of `from` points that lies under it, and how much of `WHOLE`
/// each from there on counts.
fn means(from: usize, to: usize) -> Vec<(usize, Vec<u32>)> {
    // In parts of a point, so that nothing is rounded: each new one covers `from` of them.
    let mean = |n: usize| {
        let (start, end) = (n * from, (n + 1) * from);
        let first = start / to;
        let mut left = WHOLE;
        let mut parts: Vec<u32> = (first..end.div_ceil(to))
            .map(|at| {
                let under = end.min((at + 1) * to) - start.max(at * to);
                let part = ((under * WHOLE as usize / from) as u32).min(left);
                left -= part;
                part
            })
            .collect();
        parts[0] += left;
        (first, parts)
    };
    (0..to).map(mean).collect()
}

fn turned(plane: Vec<u8>, w: usize, turn: u32) -> Vec<u8> {
    let h = plane.len() / w.max(1);
    let side = |at: &dyn Fn(usize, usize) -> usize| {
        let points = (0..w).flat_map(|down| (0..h).map(move |across| (down, across)));
        points
            .map(|(down, across)| plane[at(down, across)])
            .collect()
    };
    match turn {
        90 => side(&|down, across| (h - 1 - across) * w + down),
        180 => plane.into_iter().rev().collect(),
        270 => side(&|down, across| across * w + w - 1 - down),
        _ => plane,
    }
}

/// Its brightness and then its blue and its red at half the size, as `jsr_pictures::jpeg_of` takes
/// them, in a size that is even both ways. None where it is not as large as its shape says.
pub fn upright(shape: &Shape, bytes: &[u8], (w, h): (u32, u32)) -> Option<Vec<u8>> {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || w % 2 + h % 2 > 0 {
        return None;
    }
    let (x, y) = (shape.x as usize, shape.y as usize);
    let (wide, high) = (shape.wide as usize, shape.high as usize);
    let height = shape.height as usize;
    if x + wide > shape.stride.unsigned_abs() as usize || y + high > height {
        return None;
    }
    let own;
    let planes = if shape.layout == Layout::Rgb32 {
        own = parted(shape, bytes)?;
        let (light, half) = (wide * high, wide.div_ceil(2));
        let plane = |first, row, high| Plane {
            bytes: &own,
            first,
            step: 1,
            row,
            wide: row,
            high,
        };
        let blue = plane(light, half, high.div_ceil(2));
        let red = plane(light + half * blue.high, half, blue.high);
        [plane(0, wide, high), blue, red]
    } else {
        let row = usize::try_from(shape.stride).ok()?;
        let each = if shape.layout == Layout::P010 { 2 } else { 1 };
        let plane = |first, step, wide, high| Plane {
            bytes,
            first: first + each - 1,
            step,
            row,
            wide,
            high,
        };
        let below = row.checked_mul(height + y / 2)? + x / 2 * 2 * each;
        let (half, low) = (wide.div_ceil(2), high.div_ceil(2));
        [
            plane(y * row + x * each, each, wide, high),
            plane(below, each * 2, half, low),
            plane(below + each, each * 2, half, low),
        ]
    };
    for plane in &planes {
        plane.fits()?;
    }
    let side = matches!(shape.turn, 90 | 270);
    let mut all = Vec::with_capacity(w * h * 3 / 2);
    for (plane, by) in planes.iter().zip([1, 2, 2]) {
        let (w, h) = if side {
            (h / by, w / by)
        } else {
            (w / by, h / by)
        };
        all.extend(turned(plane.scaled(w, h), w, shape.turn));
    }
    if shape.layout != Layout::Rgb32 {
        recoloured(shape, &mut all, w, h);
    }
    Some(all)
}

/// A picture of finished colours as brightness, blue and red, its rows from above.
fn parted(shape: &Shape, bytes: &[u8]) -> Option<Vec<u8>> {
    let row = shape.stride.unsigned_abs() as usize;
    let (x, y) = (shape.x as usize, shape.y as usize);
    let (wide, high, height) = (
        shape.wide as usize,
        shape.high as usize,
        shape.height as usize,
    );
    if wide == 0
        || high == 0
        || (x + wide).checked_mul(4)? > row
        || row.checked_mul(height)? > bytes.len()
    {
        return None;
    }
    let half = wide.div_ceil(2);
    let mut light = Vec::with_capacity(wide * high * 2);
    let mut sums = vec![[0f32; 3]; half * high.div_ceil(2)];
    for down in 0..high {
        let from = if shape.stride < 0 {
            height - 1 - y - down
        } else {
            y + down
        };
        let line = bytes[from * row + x * 4..][..wide * 4].as_chunks::<4>().0;
        for (across, &[b, g, r, _]) in line.iter().enumerate() {
            let [r, g, b] = [r, g, b].map(f32::from);
            light.push((0.299 * r + 0.587 * g + 0.114 * b + 0.5) as u8);
            let sum = &mut sums[down / 2 * half + across / 2];
            sum[0] += -0.168_736 * r - 0.331_264 * g + 0.5 * b;
            sum[1] += 0.5 * r - 0.418_688 * g - 0.081_312 * b;
            sum[2] += 1.;
        }
    }
    for n in 0..2 {
        light.extend(sums.iter().map(|s| (s[n] / s[2] + 128.5) as u8));
    }
    Some(light)
}

/// From the brightness, blue and red that a video has to those of a JPEG.
fn recoloured(shape: &Shape, all: &mut [u8], w: usize, h: usize) {
    let (red, blue) = shape.shares;
    let (black, light, colour) = if shape.full {
        (0, 1., 1.)
    } else {
        (16, 255. / 219., 255. / 224.)
    };
    // What one step of each of the three makes of the three.
    let by = [(light, 0., 0.), (0., colour, 0.), (0., 0., colour)].map(|(y, cb, cr)| {
        let r = y + 2. * (1. - red) * cr;
        let b = y + 2. * (1. - blue) * cb;
        let g = (y - red * r - blue * b) / (1. - red - blue);
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        [y, (b - y) / 1.772, (r - y) / 1.402].map(|v| (v * PART as f32).round() as i32)
    });
    let half = w / 2;
    let (bright, colours) = all.split_at_mut(w * h);
    let (blues, reds) = colours.split_at_mut(half * (h / 2));
    let mut more = vec![0; half];
    let rows = bright.chunks_exact_mut(w * 2);
    for ((two, blues), reds) in rows
        .zip(blues.chunks_exact_mut(half))
        .zip(reds.chunks_exact_mut(half))
    {
        for ((b, r), more) in blues.iter_mut().zip(reds).zip(&mut more) {
            let (cb, cr) = (i32::from(*b) - 128, i32::from(*r) - 128);
            *more = by[1][0] * cb + by[2][0] * cr + PART / 2;
            // Brightness has no colour, so it adds nothing here.
            let made = |n: usize| (by[1][n] * cb + by[2][n] * cr + PART / 2).div_euclid(PART);
            (*b, *r) = (byte(made(1) + 128), byte(made(2) + 128));
        }
        for row in two.chunks_exact_mut(w) {
            for (pair, more) in row.as_chunks_mut::<2>().0.iter_mut().zip(&more) {
                *pair = pair.map(|v| byte((by[0][0] * (i32::from(v) - black) + more) >> SHIFT));
            }
        }
    }
}
const SHIFT: u32 = 14;
const PART: i32 = 1 << SHIFT;

fn byte(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// The finished colours of what `upright` made, three bytes a point.
pub fn finished(all: &[u8], w: usize) -> Vec<u8> {
    let points = all.len() / 3 * 2;
    let (light, colours) = all.split_at(points);
    let (blue, red) = colours.split_at(points / 4);
    let mut out = Vec::with_capacity(points * 3);
    for (n, y) in light.iter().enumerate() {
        let half = n / w / 2 * (w / 2) + n % w / 2;
        let (y, cb) = (f32::from(*y), f32::from(blue[half]) - 128.);
        let cr = f32::from(red[half]) - 128.;
        let g = y - 0.344_136 * cb - 0.714_136 * cr;
        out.extend([y + 1.402 * cr, g, y + 1.772 * cb].map(|v| (v + 0.5) as u8));
    }
    out
}

/// Whether an MP4 file is written in pieces, as some recorders do: then its head can't know how
/// long it is, and what the system says of it is too short. `at`: the bytes from a place on.
pub fn in_pieces(at: impl Fn(u64) -> Option<[u8; 16]>) -> bool {
    let mut from = 0u64;
    // The first piece stands right after the head, or after what a program noted between them.
    for _ in 0..16 {
        let Some([a, b, c, d, kind @ .., l0, l1, l2, l3, l4, l5, l6, l7]) = at(from) else {
            break;
        };
        if kind == *b"moof" {
            return true;
        }
        let long = match u32::from_be_bytes([a, b, c, d]) {
            1 => u64::from_be_bytes([l0, l1, l2, l3, l4, l5, l6, l7]),
            short => short.into(),
        };
        let Some(next) = from.checked_add(long).filter(|_| long >= 8) else {
            break;
        };
        from = next;
    }
    false
}

/// Whether a Matroska file that begins like this names a coding of pictures (`V_…`).
pub fn matroska_pictures(head: &[u8]) -> bool {
    // What is heard or seen begins with the first cluster. By chance anything can stand in it.
    let cluster = head.windows(4).position(|w| w == [0x1f, 0x43, 0xb6, 0x75]);
    let head = &head[..cluster.unwrap_or(head.len())];
    // CodecID, a length of one byte, the name.
    let named = |from: usize| {
        let long = usize::from(head[from + 1].checked_sub(0x80)?);
        head.get(from + 2..)?.get(..long)?.strip_prefix(b"V_")
    };
    let letters = |name: &[u8]| {
        let letter = |b: &u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b"_/.".contains(b);
        name.len() > 2 && name.iter().all(letter)
    };
    head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        && (0..head.len().saturating_sub(1))
            .any(|from| head[from] == 0x86 && named(from).is_some_and(letters))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_mp4_in_pieces_is_told_from_a_whole_one() {
        let part = |kind: &[u8; 4], more: usize| {
            let long = (8 + more as u32).to_be_bytes();
            [&long[..], kind, &vec![7; more]].concat()
        };
        let told = |file: &[u8]| {
            in_pieces(|from| {
                let rest = file.get(usize::try_from(from).ok()?..)?;
                rest.get(..16)?.try_into().ok()
            })
        };
        let head = [part(b"ftyp", 20), part(b"moov", 900)].concat();
        let film = part(b"mdat", 5000);
        assert!(!told(&[&head[..], &film].concat()));
        assert!(told(
            &[&head[..], &part(b"sidx", 40), &part(b"moof", 300), &film].concat()
        ));
        // A long film gives its length in eight bytes. One that says nothing true ends the look.
        let far = [
            &1u32.to_be_bytes()[..],
            b"free",
            &40u64.to_be_bytes(),
            &[0; 24],
        ]
        .concat();
        assert!(told(&[&head[..], &far, &part(b"moof", 300)].concat()));
        assert!(!told(&[0; 64]) && !told(&[0xff; 64]) && !told(b"moof"));
    }

    #[test]
    fn a_matroska_file_tells_whether_it_has_pictures() {
        let start = [0x1a, 0x45, 0xdf, 0xa3, 0x9f];
        let film = [&start[..], &[0x86, 0x86], b"V_FFV1"].concat();
        let talk = [&start[..], &[0x86, 0x86], b"A_OPUS"].concat();
        assert!(matroska_pictures(&film));
        assert!(!matroska_pictures(&talk) && !matroska_pictures(&film[1..]));
        assert!(!matroska_pictures(&[]) && !matroska_pictures(&film[..8]));
        // What looks like such a name within the sound, or in a picture that lies beside it, is none.
        let cluster = [0x1f, 0x43, 0xb6, 0x75];
        let heard = [&talk[..], &cluster, &[0x86, 0x86], b"V_FFV1"].concat();
        let beside = [&talk[..], &[0x86, 0x86], b"V_\x03\xf1\x7f\0", &cluster].concat();
        assert!(!matroska_pictures(&heard) && !matroska_pictures(&beside));
        assert!(matroska_pictures(&[&film[..], &cluster].concat()));
    }

    const SHAPE: Shape = Shape {
        layout: Layout::Nv12,
        height: 4,
        stride: 6,
        x: 0,
        y: 0,
        wide: 4,
        high: 4,
        aspect: (1, 1),
        turn: 0,
        shares: TV,
        full: true,
    };

    /// Four corners of 2 x 2 points, each with a brightness, a blue and a red of its own.
    fn corners(layout: Layout) -> Vec<u8> {
        let two = |n: usize| match layout {
            Layout::P010 => vec![99, n as u8],
            _ => vec![n as u8],
        };
        let light = (0..4).flat_map(|y| {
            (0..6).map(move |x| {
                if x > 3 {
                    9
                } else {
                    y / 2 * 100 + x / 2 * 50 + 40
                }
            })
        });
        let colour =
            (0..2).flat_map(|y| (0..6).map(move |x| if x > 3 { 9 } else { 100 + y * 20 + x * 10 }));
        light.chain(colour).flat_map(two).collect()
    }

    #[test]
    fn a_picture_is_turned_upright_with_its_colours() {
        for layout in [Layout::Nv12, Layout::P010] {
            let bytes = corners(layout);
            let stride = if layout == Layout::P010 { 12 } else { 6 };
            for (turn, light, blue) in [
                (0, [40, 90, 140, 190], [100, 120, 120, 140]),
                (90, [140, 40, 190, 90], [120, 100, 140, 120]),
                (180, [190, 140, 90, 40], [140, 120, 120, 100]),
                (270, [90, 190, 40, 140], [120, 140, 100, 120]),
            ] {
                let shape = Shape {
                    layout,
                    stride,
                    turn,
                    ..SHAPE
                };
                let all = upright(&shape, &bytes, (4, 4)).expect("as large as it says");
                assert_eq!(
                    [all[0], all[2], all[8], all[10]],
                    light,
                    "{layout:?} {turn}"
                );
                assert_eq!(all[16..20], blue, "{layout:?} {turn}");
                assert_eq!(all[20..], blue.map(|b| b + 10), "{layout:?} {turn}");
            }
        }
    }

    #[test]
    fn finished_colours_are_read_from_above_and_from_below() {
        // Red above, blue below, and a column beside them that is not seen.
        let row = |point: [u8; 4]| [point, point, [77; 4]].concat();
        let (red, blue) = ([0, 0, 255, 0], [255, 0, 0, 0]);
        for stride in [12, -12] {
            let mut rows = [red, red, blue, blue].map(row);
            if stride < 0 {
                rows.reverse();
            }
            let shape = Shape {
                layout: Layout::Rgb32,
                stride,
                wide: 2,
                ..SHAPE
            };
            let all = upright(&shape, &rows.concat(), (2, 4)).expect("a picture");
            let seen = finished(&all, 2);
            assert!(
                near(&seen[..3], [255, 0, 0]) && near(&seen[21..], [0, 0, 255]),
                "{seen:?}"
            );
        }
    }

    fn near(seen: &[u8], meant: [u8; 3]) -> bool {
        seen.iter().zip(meant).all(|(a, b)| a.abs_diff(b) <= 3)
    }

    #[test]
    fn colours_are_those_the_file_means() {
        // The same three colours as television, high definition and wide colours write them.
        for (shares, all) in [
            (TV, [[81, 90, 240], [145, 54, 34], [41, 240, 110]]),
            (HD, [[63, 102, 240], [173, 42, 26], [32, 240, 118]]),
            (HDR, [[74, 97, 240], [164, 47, 25], [29, 240, 119]]),
        ] {
            for ([y, cb, cr], meant) in all.into_iter().zip([[255, 0, 0], [0, 255, 0], [0, 0, 255]])
            {
                let shape = Shape {
                    stride: 2,
                    height: 2,
                    wide: 2,
                    high: 2,
                    shares,
                    full: false,
                    ..SHAPE
                };
                let made = upright(&shape, &[y, y, y, y, cb, cr], (2, 2)).expect("a picture");
                let seen = finished(&made, 2);
                assert!(near(&seen[..3], meant), "{shares:?} {meant:?}: {seen:?}");
            }
        }
        let white = Shape {
            full: false,
            ..SHAPE
        };
        let made = upright(&white, &[[235; 24].as_slice(), &[128; 12]].concat(), (4, 4));
        assert_eq!(
            made.expect("a picture"),
            [[255; 16].as_slice(), &[128; 8]].concat()
        );
    }

    #[test]
    fn a_smaller_picture_is_the_mean_of_the_large_one() {
        for (from, to) in [(3, 2), (1920, 1280), (7, 7), (2, 6), (4097, 2), (1, 2)] {
            let all = means(from, to);
            assert!(
                all.iter()
                    .all(|(_, parts)| parts.iter().sum::<u32>() == WHOLE)
            );
            let (last, parts) = all.last().expect("one at least");
            assert_eq!(last + parts.len(), from, "{from} to {to}");
        }
        let plane = Plane {
            bytes: &[0, 90, 240, 0, 90, 240, 30, 30, 30],
            first: 0,
            step: 1,
            row: 3,
            wide: 3,
            high: 3,
        };
        assert_eq!(plane.scaled(1, 1), [83]);
        assert_eq!(plane.scaled(2, 1), [30, 137]);
    }

    #[test]
    fn a_picture_smaller_than_it_says_is_none() {
        for layout in [Layout::Nv12, Layout::P010, Layout::Rgb32] {
            let (stride, bytes) = match layout {
                Layout::Nv12 => (6, 36),
                Layout::P010 => (12, 72),
                Layout::Rgb32 => (24, 96),
            };
            let shape = Shape {
                layout,
                stride,
                ..SHAPE
            };
            let all = vec![7; bytes];
            assert!(upright(&shape, &all, (4, 4)).is_some(), "{layout:?}");
            assert!(upright(&shape, &all[..bytes - 3 * stride as usize / 6 - 1], (4, 4)).is_none());
            for wrong in [
                Shape { wide: 7, ..shape },
                Shape {
                    x: u32::MAX,
                    ..shape
                },
                Shape { y: 1, ..shape },
                Shape { wide: 0, ..shape },
                Shape { high: 0, ..shape },
                Shape { stride: 0, ..shape },
                Shape {
                    height: u32::MAX,
                    high: u32::MAX,
                    ..shape
                },
                Shape {
                    height: u32::MAX,
                    ..shape
                },
            ] {
                assert!(upright(&wrong, &all, (4, 4)).is_none(), "{wrong:?}");
            }
            assert!(
                upright(&shape, &all, (3, 4)).is_none() && upright(&shape, &all, (0, 0)).is_none()
            );
        }
    }

    #[test]
    fn its_size_is_even_bounded_and_of_its_own_shape() {
        let of = |wide, high, aspect, turn| {
            size(&Shape {
                wide,
                high,
                aspect,
                turn,
                ..SHAPE
            })
        };
        assert_eq!(of(1280, 720, (1, 1), 0), (1280, 720));
        assert_eq!(of(1920, 1080, (1, 1), 270), (720, 1280));
        assert_eq!(of(720, 576, (16, 15), 0), (768, 576));
        assert_eq!(of(352, 288, (0, 0), 0), (352, 288));
        for (w, h) in [
            (1, 1),
            (8192, 2),
            (2, 8192),
            (u32::MAX, 1),
            (1, u32::MAX),
            (7680, 4320),
        ] {
            let (w, h) = of(w, h, (1, 1), 0);
            let points = u64::from(w) * u64::from(h);
            assert!(
                w % 2 == 0 && h % 2 == 0 && (4..=POINTS).contains(&points),
                "{w} x {h}"
            );
        }
    }
}
