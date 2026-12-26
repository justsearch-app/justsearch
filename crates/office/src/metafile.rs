//! Pictures kept as drawing orders: Windows metafiles, old (WMF) and enhanced (EMF). They leave
//! here as lines, areas, words and the number of a picture among them, never as code to run.
//! Layouts after MS-WMF and MS-EMF; orders of EMF+ are left to the plain ones beside them.
mod dots;
mod emf;
mod play;
mod wmf;

use crate::Error;
use crate::web_encoding::{Charset, decode};
use dots::{about, mixed, renewed, shown};
use emf::emf;
use play::Play;
use serde_json::Value;
use std::time::Instant;
use wmf::wmf;

/// Orders, numbers of all outlines, letters, cuts and pictures of one drawing.
const ORDERS: usize = 400_000;
const PARTS: usize = 20_000;
const NUMBERS: usize = 600_000;
const LETTERS: usize = 60_000;
const CLIPS: usize = 2000;
const PICTURES: usize = 200;
const OBJECTS: usize = 65_536;
const SAVES: usize = 256;

type Point = (f64, f64);
type Color = [u8; 3];

/// What a metafile draws: its own frame, what stands in it from the back to the front, the cuts
/// some of it is seen through, and where its pictures lie in the file.
#[derive(Default)]
pub struct Metafile {
    pub view: [f64; 4],
    pub parts: Vec<Value>,
    pub clips: Vec<Value>,
    pictures: Vec<(std::ops::Range<usize>, std::ops::Range<usize>)>,
    /// How much there is to paint, in numbers.
    pub weight: usize,
}

/// Bytes read in little-endian order; beyond the end there is nothing.
#[derive(Clone, Copy)]
struct From<'a>(&'a [u8]);
impl<'a> From<'a> {
    fn cut(self, at: usize, n: usize) -> Option<&'a [u8]> {
        self.0.get(at..at.checked_add(n)?)
    }
    fn u16(self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.cut(at, 2)?.try_into().ok()?))
    }
    fn i16(self, at: usize) -> Option<f64> {
        self.u16(at).map(|v| f64::from(v.cast_signed()))
    }
    fn u32(self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.cut(at, 4)?.try_into().ok()?))
    }
    fn size(self, at: usize) -> Option<usize> {
        self.u32(at).map(|v| v as usize)
    }
    fn i32(self, at: usize) -> Option<f64> {
        self.u32(at).map(|v| f64::from(v.cast_signed()))
    }
    fn f32(self, at: usize) -> Option<f64> {
        let v = f64::from(f32::from_bits(self.u32(at)?));
        v.is_finite().then_some(v)
    }
    fn color(self, at: usize) -> Option<Color> {
        self.cut(at, 3)?.try_into().ok()
    }
    fn long(self, at: usize) -> Option<Point> {
        Some((self.i32(at)?, self.i32(at + 4)?))
    }
    fn short(self, at: usize) -> Option<Point> {
        Some((self.i16(at)?, self.i16(at + 2)?))
    }
}

/// The view, its parts and cuts. None if it is no metafile, or draws only what isn't known here.
pub fn read(bytes: &[u8], until: Option<Instant>) -> Result<Option<Metafile>, Error> {
    let f = From(bytes);
    let mut play = Play::new();
    let known = if f.u32(0) == Some(1) && f.u32(40) == Some(0x464D_4520) {
        emf(f, &mut play, until)?
    } else if f.u32(0) == Some(0x9AC6_CDD7) {
        let size = (|| Some((f.short(6)?, f.short(10)?)))();
        wmf(
            From(bytes.get(22..).unwrap_or_default()),
            22,
            size,
            &mut play,
            until,
        )?
    } else if matches!(f.u16(0), Some(1 | 2)) && f.u16(2) == Some(9) {
        wmf(f, 0, None, &mut play, until)?
    } else {
        None
    };
    let drawn = known.is_some() && !play.out.parts.is_empty();
    let sound = |v: [f64; 4]| v.iter().all(|v| v.is_finite()) && v[2] > 0.0 && v[3] > 0.0;
    play.out.weight = play.numbers + play.out.parts.len() * 16;
    Ok(drawn.then_some(play.out).filter(|m| sound(m.view)))
}

impl Metafile {
    /// One of its pictures as a file of its own.
    pub fn picture(&self, bytes: &[u8], n: usize) -> Option<Vec<u8>> {
        let (about, points) = self.pictures.get(n)?;
        let (about, points) = (bytes.get(about.clone())?, bytes.get(points.clone())?);
        let head = From(about);
        let renewed = (head.u32(0)? == 12).then(|| renewed(head)).flatten();
        let about = renewed.as_deref().unwrap_or(about);
        // A photo or a drawing of its own kind, kept whole.
        if about.len() >= 40 && matches!(From(about).u32(16)?, 4 | 5) {
            return Some(points.to_vec());
        }
        let mut out = Vec::new();
        out.try_reserve_exact(14 + about.len() + points.len())
            .ok()?;
        out.extend(b"BM");
        let from = u32::try_from(14 + about.len()).ok()?;
        out.extend(
            from.checked_add(u32::try_from(points.len()).ok()?)?
                .to_le_bytes(),
        );
        out.extend([0; 4]);
        out.extend(from.to_le_bytes());
        out.extend(about);
        out.extend(points);
        Some(out)
    }
}

fn western(bytes: &[u8]) -> String {
    // A mark at the start would choose another way to read it; two letters are no mark here.
    bytes
        .iter()
        .map(|b| decode(&[*b], Charset::Windows1252).0)
        .collect()
}

/// Points of one order, with how many there are at the given place.
fn some(f: From<'_>, count: usize, at: usize, short: bool) -> Vec<Point> {
    let step = if short { 4 } else { 8 };
    (0..count.min(f.0.len() / step))
        .map_while(|i| {
            let at = at + i * step;
            if short { f.short(at) } else { f.long(at) }
        })
        .collect()
}
