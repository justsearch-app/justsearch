//! Writes a picture as an ordinary JPEG (ITU-T T.81, baseline, colours at half the size), as fast as
//! a video needs it: some milliseconds for 1280 x 720. It gets bare values, never a file.
use std::f32::consts::FRAC_1_SQRT_2;

/// Where in a block the n-th value of the way from coarse to fine stands.
const WAY: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
/// The tables of Annex K, in the order of rows.
const LIGHT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const COLOUR: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];
/// Of these tables: small steps, for a picture that is seen large.
const PERCENT: u32 = 30;

/// How many codes there are of each length, and what they stand for.
type Codes = ([u8; 16], &'static [u8]);
const LIGHT_DC: Codes = (
    [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
);
const COLOUR_DC: Codes = (
    [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
);
const LIGHT_AC: Codes = (
    [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
    &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52,
        0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25,
        0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
        0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
        0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3,
        0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8,
        0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
);
const COLOUR_AC: Codes = (
    [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
        0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33,
        0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18,
        0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63,
        0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
        0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
        0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7,
        0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
);

type Block = [f32; 64];

/// Code and length for each value, by the lengths of a table.
fn codes((counts, values): Codes) -> [(u32, u32); 256] {
    let mut all = [(0, 0); 256];
    let (mut code, mut values) = (0, values.iter());
    for (length, &count) in (1..).zip(&counts) {
        for &value in values.by_ref().take(count.into()) {
            all[usize::from(value)] = (code, length);
            code += 1;
        }
        code <<= 1;
    }
    all
}

/// The parts of a colour kind: its codes, and by what each value is multiplied before rounding.
struct Kind {
    steps: [u8; 64],
    dc: [(u32, u32); 256],
    ac: [(u32, u32); 256],
    by: Block,
}
impl Kind {
    fn of(table: &[u8; 64], dc: Codes, ac: Codes) -> Self {
        let steps = table.map(|step| ((u32::from(step) * PERCENT + 50) / 100).clamp(1, 255) as u8);
        // What `waves` leaves out, so that it needs fewer multiplications.
        let left: [f32; 8] = std::array::from_fn(|k| {
            let angle = k as f32 * std::f32::consts::PI / 16.;
            if k == 0 {
                1.
            } else {
                angle.cos() * 2f32.sqrt()
            }
        });
        let by =
            std::array::from_fn(|n| 1. / (f32::from(steps[n]) * left[n / 8] * left[n % 8] * 8.));
        let (dc, ac) = (codes(dc), codes(ac));
        Self { steps, dc, ac, by }
    }
}

/// Eight values as waves (Arai, Agui, Nakajima 1988), each still to be multiplied (`Kind::by`).
fn waves(v: &mut Block, at: usize, step: usize) {
    let [a, b, c, d, e, f, g, h] = std::array::from_fn(|n| v[at + n * step]);
    let (s0, s1, s2, s3) = (a + h, b + g, c + f, d + e);
    let (d0, d1, d2, d3) = (a - h, b - g, c - f, d - e);
    let (p0, p1, p2, p3) = (s0 + s3, s1 + s2, s1 - s2, s0 - s3);
    let z = (p2 + p3) * FRAC_1_SQRT_2;
    let (q0, q1, q2) = (d3 + d2, d2 + d1, d1 + d0);
    let z5 = (q0 - q2) * 0.382_683_43;
    let (z2, z4) = (q0 * 0.541_196_1 + z5, q2 * 1.306_563 + z5);
    let z3 = q1 * FRAC_1_SQRT_2;
    let (z11, z13) = (d0 + z3, d0 - z3);
    let done = [
        p0 + p1,
        z11 + z4,
        p3 + z,
        z13 - z2,
        p0 - p1,
        z13 + z2,
        p3 - z,
        z11 - z4,
    ];
    for (n, one) in done.into_iter().enumerate() {
        v[at + n * step] = one;
    }
}

struct Out {
    bytes: Vec<u8>,
    bits: u64,
    count: u32,
}
impl Out {
    fn put(&mut self, code: u32, length: u32) {
        self.bits = self.bits << length | u64::from(code);
        self.count += length;
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.bits >> self.count) as u8;
            self.bytes.push(byte);
            if byte == 0xff {
                self.bytes.push(0);
            }
        }
    }

    /// `before`: the first value of the block before, of which only the difference is written.
    fn block(&mut self, mut v: Block, kind: &Kind, before: &mut i32) {
        for row in 0..8 {
            waves(&mut v, row * 8, 1);
        }
        for column in 0..8 {
            waves(&mut v, column, 8);
        }
        let all: [i32; 64] = std::array::from_fn(|n| {
            let one = v[n] * kind.by[n];
            (one + 0.5f32.copysign(one)) as i32
        });
        let first = all[0] - std::mem::replace(before, all[0]);
        self.value(first, 0, &kind.dc);
        let mut none = 0;
        for &at in &WAY[1..] {
            if all[at] == 0 {
                none += 1;
                continue;
            }
            while none > 15 {
                let (code, length) = kind.ac[0xf0];
                self.put(code, length);
                none -= 16;
            }
            // Eight bits a point give ten for a wave.
            self.value(all[at].clamp(-1023, 1023), none << 4, &kind.ac);
            none = 0;
        }
        if none > 0 {
            let (code, length) = kind.ac[0];
            self.put(code, length);
        }
    }

    fn value(&mut self, value: i32, before: usize, codes: &[(u32, u32); 256]) {
        let size = 32 - value.unsigned_abs().leading_zeros();
        let (code, length) = codes[before | size as usize];
        self.put(code, length);
        let bits = if value < 0 { value - 1 } else { value } as u32;
        self.put(bits & ((1 << size) - 1), size);
    }

    fn part(&mut self, name: u8, bytes: &[u8]) {
        self.bytes.extend([0xff, name]);
        self.bytes.extend((bytes.len() as u16 + 2).to_be_bytes());
        self.bytes.extend(bytes);
    }
}

/// `planes`: the brightness of each point, row after row, then their blue and their red (128 is none)
/// at half the size. None unless that is as much as the size says, which is even both ways.
pub fn jpeg_of(planes: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let (w, h) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
    let (wide, high) = (usize::from(w), usize::from(h));
    let odd = wide % 2 + high % 2 > 0;
    if odd || wide == 0 || high == 0 || planes.len() != wide * high / 2 * 3 {
        return None;
    }
    let (points, colours) = planes.split_at(wide * high);
    let (blues, reds) = colours.split_at(colours.len() / 2);
    let light = Kind::of(&LIGHT, LIGHT_DC, LIGHT_AC);
    let colour = Kind::of(&COLOUR, COLOUR_DC, COLOUR_AC);
    let mut out = Out {
        bytes: Vec::with_capacity(planes.len() / 6 + 1024),
        bits: 0,
        count: 0,
    };
    out.bytes.extend([0xff, 0xd8]);
    out.part(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    for (n, kind) in [(0, &light), (1, &colour)] {
        let mut table = vec![n];
        table.extend(WAY.map(|at| kind.steps[at]));
        out.part(0xdb, &table);
    }
    let ([h0, h1], [w0, w1]) = (h.to_be_bytes(), w.to_be_bytes());
    out.part(
        0xc0,
        &[8, h0, h1, w0, w1, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1],
    );
    for (n, (counts, values)) in [
        (0, LIGHT_DC),
        (0x10, LIGHT_AC),
        (1, COLOUR_DC),
        (0x11, COLOUR_AC),
    ] {
        out.part(0xc4, &[&[n], &counts[..], values].concat());
    }
    out.part(0xda, &[3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);
    let mut before = [0; 3];
    for top in (0..high).step_by(16) {
        for left in (0..wide).step_by(16) {
            // Beyond its edges a picture goes on as it ends.
            let block =
                |plane: &[u8], wide: usize, high: usize, left: usize, top: usize| -> Block {
                    let mut all = [0.; 64];
                    for (y, line) in all.as_chunks_mut::<8>().0.iter_mut().enumerate() {
                        let row = &plane[(top + y).min(high - 1) * wide..][..wide];
                        for (x, one) in line.iter_mut().enumerate() {
                            *one = f32::from(row[(left + x).min(wide - 1)]) - 128.;
                        }
                    }
                    all
                };
            let bright = [(0, 0), (8, 0), (0, 8), (8, 8)]
                .map(|(x, y)| block(points, wide, high, left + x, top + y));
            let [blue, red] =
                [blues, reds].map(|plane| block(plane, wide / 2, high / 2, left / 2, top / 2));
            for one in bright {
                out.block(one, &light, &mut before[0]);
            }
            out.block(blue, &colour, &mut before[1]);
            out.block(red, &colour, &mut before[2]);
        }
    }
    // The last byte is filled up with ones.
    out.put(0x7f, 7);
    out.bytes.extend([0xff, 0xd9]);
    Some(out.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Settings, formats};

    fn back(bytes: &[u8]) -> Vec<u8> {
        let (picture, turn) = formats::color_jpeg(bytes, Settings::default()).expect("a JPEG");
        assert_eq!(turn, 1);
        picture.rgb
    }

    /// A smooth picture of finished colours, and the same as planes.
    fn smooth(w: u32, h: u32) -> (Vec<u8>, Vec<u8>) {
        let at = |x: u32, y: u32| {
            [x * 255 / w, y * 255 / h, (x + y) * 127 / (w + h) + 60].map(|v| v as f32)
        };
        let all = |w, h| (0..w * h).map(move |n| (n % w, n / w));
        let rgb = all(w, h).flat_map(|(x, y)| at(x, y).map(|v| v as u8));
        let colour = |by: [f32; 3]| {
            all(w / 2, h / 2).map(move |(x, y)| {
                let [r, g, b] = at(x * 2, y * 2);
                (by[0] * r + by[1] * g + by[2] * b + 128.) as u8
            })
        };
        let light = all(w, h).map(|(x, y)| {
            let [r, g, b] = at(x, y);
            (0.299 * r + 0.587 * g + 0.114 * b) as u8
        });
        let planes = light
            .chain(colour([-0.169, -0.331, 0.5]))
            .chain(colour([0.5, -0.419, -0.081]));
        (rgb.collect(), planes.collect())
    }

    #[test]
    fn a_written_picture_is_read_back_as_it_was_in_every_size() {
        for (w, h) in [(2, 2), (16, 16), (18, 10), (320, 180), (250, 132)] {
            let (rgb, planes) = smooth(w, h);
            let made = jpeg_of(&planes, w, h).expect("a picture");
            let seen = back(&made);
            assert_eq!(seen.len(), rgb.len(), "{w} x {h}");
            let off: u64 = seen
                .iter()
                .zip(&rgb)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            // Two points of a tiny picture have one colour.
            let most = if w == 2 { 40 } else { 5 };
            assert!(
                off < rgb.len() as u64 * most,
                "{w} x {h}: {off} of {}",
                rgb.len()
            );
        }
    }

    #[test]
    fn hard_edges_and_noise_stay_in_bounds() {
        let mut n = 7u32;
        let noise: Vec<u8> = (0..64 * 48 / 2 * 3)
            .map(|_| {
                n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                if n >> 30 & 1 == 0 { 0 } else { 255 }
            })
            .collect();
        let made = jpeg_of(&noise, 64, 48).expect("a picture");
        assert_eq!(back(&made).len(), 64 * 48 * 3);
        for (w, h) in [(64, 46), (0, 0), (4608, 0), (3, 1024), (1, 3072)] {
            assert!(jpeg_of(&noise, w, h).is_none(), "{w} x {h}");
        }
    }
}
