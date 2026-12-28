//! WAV files (RIFF with numbers as they are): one minute as 16-bit samples, 16,000 a second, one
//! channel. It runs in the bounded helper only.
use crate::{MINUTE, RATE};
use std::io::{self, Read, Seek, SeekFrom};

/// Why a file gives no samples here.
#[derive(Debug, PartialEq, Eq)]
pub enum Unread {
    /// Another coding, for a decoder.
    Other,
    /// It breaks its own form.
    Broken(&'static str),
    /// Its bytes could not be read now.
    Io(String),
}
impl From<io::Error> for Unread {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::UnexpectedEof => Self::Broken("the file ends early"),
            _ => Self::Io(error.to_string()),
        }
    }
}

/// Parts before the sound itself; ordinary files have fewer than ten.
const MAX_CHUNKS: usize = 1_000;
const MAX_CHANNELS: usize = 32;
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

#[derive(Clone, Copy, Debug)]
enum Coding {
    Unsigned8,
    Signed16,
    Signed24,
    Signed32,
    Float32,
    Float64,
}
impl Coding {
    fn of(format: u16, bits: u16) -> Option<Self> {
        Some(match (format, bits) {
            (1, 8) => Self::Unsigned8,
            (1, 16) => Self::Signed16,
            (1, 24) => Self::Signed24,
            (1, 32) => Self::Signed32,
            (3, 32) => Self::Float32,
            (3, 64) => Self::Float64,
            _ => return None,
        })
    }
    fn bytes(self) -> usize {
        match self {
            Self::Unsigned8 => 1,
            Self::Signed16 => 2,
            Self::Signed24 => 3,
            Self::Signed32 | Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }
    /// From -1 to 1.
    fn value(self, b: &[u8]) -> f32 {
        let value = match (self, b) {
            (Self::Unsigned8, &[a]) => (f32::from(a) - 128.0) / 128.0,
            (Self::Signed16, &[a, b]) => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
            (Self::Signed24, &[a, b, c]) => {
                i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0
            }
            (Self::Signed32, &[a, b, c, d]) => {
                i32::from_le_bytes([a, b, c, d]) as f32 / 2_147_483_648.0
            }
            (Self::Float32, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
            (Self::Float64, &[a, b, c, d, e, f, g, h]) => {
                f64::from_le_bytes([a, b, c, d, e, f, g, h]) as f32
            }
            _ => 0.0,
        };
        if value.is_finite() { value } else { 0.0 }
    }
}

#[derive(Debug)]
struct Shape {
    coding: Coding,
    channels: usize,
    rate: u32,
    /// Where the sound begins, and how many samples of each channel there are.
    start: u64,
    frames: u64,
}
impl Shape {
    fn frame(&self) -> usize {
        self.channels * self.coding.bytes()
    }
}

fn shape(file: &mut (impl Read + Seek)) -> Result<Shape, Unread> {
    let length = file.seek(SeekFrom::End(0))?;
    file.rewind()?;
    let mut head = [0; 12];
    file.read_exact(&mut head)?;
    if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
        return Err(Unread::Other);
    }
    let mut format = None;
    for _ in 0..MAX_CHUNKS {
        let mut head = [0; 8];
        file.read_exact(&mut head)?;
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        let start = file.stream_position()?;
        match &head[..4] {
            b"fmt " => {
                let mut bytes = Vec::new();
                file.take(u64::from(size.min(40))).read_to_end(&mut bytes)?;
                format = Some(describe(&bytes)?);
            }
            b"data" => {
                let (coding, channels, rate) = format.ok_or(Unread::Broken("no format"))?;
                let mut shape = Shape {
                    coding,
                    channels,
                    rate,
                    start,
                    frames: 0,
                };
                // A recorder that was cut off leaves the length at 0 or at its largest.
                let there = length - start;
                let bytes = match size {
                    0 | u32::MAX => there,
                    size => u64::from(size).min(there),
                };
                shape.frames = bytes / shape.frame() as u64;
                return Ok(shape);
            }
            _ => {}
        }
        // Parts begin at even places.
        let next = start + u64::from(size) + u64::from(size % 2);
        if next > length {
            return Err(Unread::Broken("a part reaches past the end"));
        }
        file.seek(SeekFrom::Start(next))?;
    }
    Err(Unread::Broken("too many parts"))
}

fn describe(b: &[u8]) -> Result<(Coding, usize, u32), Unread> {
    let two = |at: usize| Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]));
    let (Some(mut format), Some(channels), Some(low), Some(high), Some(align), Some(bits)) =
        (two(0), two(2), two(4), two(6), two(12), two(14))
    else {
        return Err(Unread::Broken("the format is cut short"));
    };
    // The extensible form names the coding again at the start of an identifier.
    if format == 0xfffe {
        format = two(24).ok_or(Unread::Broken("the format is cut short"))?;
    }
    let coding = Coding::of(format, bits).ok_or(Unread::Other)?;
    let rate = u32::from(low) | u32::from(high) << 16;
    let channels = usize::from(channels);
    if !(1..=MAX_CHANNELS).contains(&channels)
        || !RATES.contains(&rate)
        || usize::from(align) != channels * coding.bytes()
    {
        return Err(Unread::Broken("an impossible format"));
    }
    Ok((coding, channels, rate))
}

/// The samples of one minute (from 0): none after the end.
pub fn minute(file: &mut (impl Read + Seek), minute: u32) -> Result<Vec<i16>, Unread> {
    let shape = shape(file)?;
    let first = u64::from(minute) * MINUTE as u64;
    let curve = Curve::new(shape.rate);
    let count = curve.count(shape.frames, first);
    if count == 0 {
        return Ok(Vec::new());
    }
    let (from, to) = curve.span(first, count);
    let to = to.min(shape.frames);
    let frame = shape.frame();
    file.seek(SeekFrom::Start(shape.start + from * frame as u64))?;
    let mut file = file.take((to - from) * frame as u64);
    let mut mono = Vec::with_capacity((to - from) as usize);
    let mut block = vec![0; frame * 4096];
    loop {
        let mut filled = 0;
        while filled < block.len() {
            match file.read(&mut block[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        for frame in block[..filled].chunks_exact(frame) {
            let sum: f32 = frame
                .chunks_exact(shape.coding.bytes())
                .map(|b| shape.coding.value(b))
                .sum();
            mono.push(sum / shape.channels as f32);
        }
        if filled < block.len() {
            break;
        }
    }
    Ok(curve.samples(&mono, from, shape.frames, first))
}

/// Another number of samples a second: a windowed sinc that also takes away what the new
/// number cannot hold.
pub(crate) struct Curve {
    /// Of their samples and ours in one round, after which the shares repeat.
    theirs: u64,
    ours: u64,
    /// Samples to each side.
    reach: u64,
    /// The shares for each of our samples in a round.
    shares: Vec<Vec<f32>>,
}

impl Curve {
    /// Waves of the narrowest tone kept, to each side.
    const WAVES: f64 = 16.0;

    pub(crate) fn new(rate: u32) -> Self {
        let (mut a, mut b) = (rate, RATE);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let (theirs, ours) = (rate / a, RATE / a);
        if theirs == ours {
            return Self {
                theirs: 1,
                ours: 1,
                reach: 0,
                shares: vec![vec![1.0]],
            };
        }
        // A little below half the smaller number, so that the slope ends there.
        let keep = (f64::from(RATE) / f64::from(rate)).min(1.0) * 0.95;
        let reach = (Self::WAVES / keep).ceil();
        let shares = (0..ours)
            .map(|n| {
                let part = f64::from((n * theirs) % ours) / f64::from(ours);
                let raw: Vec<f64> = (-(reach as i64)..=reach as i64)
                    .map(|i| {
                        let x = i as f64 - part;
                        let window = (std::f64::consts::FRAC_PI_2 * x / (reach + 1.0)).cos();
                        let y = std::f64::consts::PI * x * keep;
                        let sinc = if y == 0.0 { 1.0 } else { y.sin() / y };
                        sinc * window * window
                    })
                    .collect();
                let sum: f64 = raw.iter().sum();
                raw.into_iter().map(|v| (v / sum) as f32).collect()
            })
            .collect();
        Self {
            theirs: u64::from(theirs),
            ours: u64::from(ours),
            reach: reach as u64,
            shares,
        }
    }

    /// How many of our samples one minute has, from `first` on, in a sound of `frames` of theirs.
    fn count(&self, frames: u64, first: u64) -> u64 {
        let all = u128::from(frames) * u128::from(self.ours);
        let all = all.div_ceil(u128::from(self.theirs)) as u64;
        all.saturating_sub(first).min(MINUTE as u64)
    }

    /// Which of their samples `count` of ours are made from.
    pub(crate) fn span(&self, first: u64, count: u64) -> (u64, u64) {
        let of = |n: u64| n * self.theirs / self.ours;
        let from = of(first).saturating_sub(self.reach);
        (from, of(first + count) + self.reach + 1)
    }

    /// Our samples of one minute, from `first` on. `mono` begins at their sample `from`; the
    /// whole sound has `frames`.
    pub(crate) fn samples(&self, mono: &[f32], from: u64, frames: u64, first: u64) -> Vec<i16> {
        (first..first + self.count(frames, first))
            .map(|n| {
                let value = self.at(mono, from, n);
                (value * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16
            })
            .collect()
    }

    /// Our sample `n` of the whole sound. `mono` begins at their sample `from`.
    fn at(&self, mono: &[f32], from: u64, n: u64) -> f32 {
        let middle = n / self.ours * self.theirs + n % self.ours * self.theirs / self.ours;
        self.shares[(n % self.ours) as usize]
            .iter()
            .enumerate()
            .filter_map(|(i, share)| {
                let at = (middle + i as u64).checked_sub(self.reach + from)?;
                Some(share * mono.get(usize::try_from(at).ok()?)?)
            })
            .sum()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    pub(crate) fn wav(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let align = channels * (bits / 8);
        let mut out = b"RIFF\0\0\0\0WAVEjunk\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
        for n in [format, channels] {
            out.extend(n.to_le_bytes());
        }
        out.extend(rate.to_le_bytes());
        out.extend((rate * u32::from(align)).to_le_bytes());
        out.extend(align.to_le_bytes());
        out.extend(bits.to_le_bytes());
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    fn tone(rate: u32, hertz: f64, samples: usize) -> Vec<i16> {
        (0..samples)
            .map(|n| {
                let turn = std::f64::consts::TAU * hertz * n as f64 / f64::from(rate);
                (turn.sin() * 16_000.0) as i16
            })
            .collect()
    }

    fn bytes(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn read(file: &[u8], n: u32) -> Result<Vec<i16>, Unread> {
        minute(&mut Cursor::new(file), n)
    }

    #[test]
    fn samples_at_our_rate_come_out_as_they_are_minute_by_minute() {
        let all = tone(RATE, 440.0, MINUTE + 5_000);
        let file = wav(1, 1, RATE, 16, &bytes(&all));
        assert_eq!(read(&file, 0).unwrap(), all[..MINUTE]);
        assert_eq!(read(&file, 1).unwrap(), all[MINUTE..]);
        assert_eq!(read(&file, 2).unwrap(), []);
        assert_eq!(read(&file, u32::MAX).unwrap(), []);
    }

    #[test]
    fn every_kind_of_number_gives_the_same_sound() {
        let ours = tone(RATE, 440.0, 4_000);
        let each = |f: &dyn Fn(i16) -> Vec<u8>| ours.iter().flat_map(|&v| f(v)).collect::<Vec<_>>();
        for (format, bits, data) in [
            (1, 8, each(&|v| vec![((v >> 8) + 128) as u8])),
            (
                1,
                24,
                each(&|v| (i32::from(v) << 8).to_le_bytes()[..3].to_vec()),
            ),
            (
                1,
                32,
                each(&|v| (i32::from(v) << 16).to_le_bytes().to_vec()),
            ),
            (
                3,
                32,
                each(&|v| (f32::from(v) / 32_768.0).to_le_bytes().to_vec()),
            ),
            (
                3,
                64,
                each(&|v| (f64::from(v) / 32_768.0).to_le_bytes().to_vec()),
            ),
        ] {
            let got = read(&wav(format, 1, RATE, bits, &data), 0).unwrap();
            assert_eq!(got.len(), ours.len());
            let most = if bits == 8 { 256 } else { 1 };
            let near = got.iter().zip(&ours).all(|(a, b)| a.abs_diff(*b) <= most);
            assert!(near, "{format} {bits}");
        }
        // Two channels become their mean.
        let both: Vec<i16> = ours.iter().flat_map(|&v| [v, 0]).collect();
        let got = read(&wav(1, 2, RATE, 16, &bytes(&both)), 0).unwrap();
        assert!(got.iter().zip(&ours).all(|(a, b)| a.abs_diff(b / 2) <= 1));
        // No number stays no sound.
        let strange = [f32::NAN, f32::INFINITY, 0.5]
            .map(f32::to_le_bytes)
            .concat();
        assert_eq!(
            read(&wav(3, 1, RATE, 32, &strange), 0),
            Ok(vec![0, 0, 16_384])
        );
    }

    #[test]
    fn another_rate_keeps_the_tones_that_fit_and_loses_the_others() {
        let loud = |samples: &[i16]| {
            let sum: f64 = samples.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
            (sum / samples.len() as f64).sqrt()
        };
        for rate in [8_000, 11_025, 44_100, 48_000] {
            let file = wav(
                1,
                1,
                rate,
                16,
                &bytes(&tone(rate, 1_000.0, rate as usize * 61)),
            );
            let first = read(&file, 0).unwrap();
            let second = read(&file, 1).unwrap();
            assert_eq!((first.len(), second.len()), (MINUTE, RATE as usize));
            // The same tone at the same places, also across the minute.
            let expected = tone(RATE, 1_000.0, MINUTE + 16_000);
            for (got, expected) in [
                (&first[200..], &expected[200..MINUTE]),
                (&second[..15_000], &expected[MINUTE..MINUTE + 15_000]),
            ] {
                let far = got.iter().zip(expected).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(far.unwrap() < 120, "{rate}: {far:?}");
            }
        }
        // 12 kHz cannot be held by 16,000 samples a second and must not come back as another tone.
        let file = wav(1, 1, 48_000, 16, &bytes(&tone(48_000, 12_000.0, 48_000)));
        assert!(loud(&read(&file, 0).unwrap()[500..15_500]) < 20.0);
    }

    #[test]
    fn a_file_out_of_form_is_refused_by_its_reason() {
        let good = wav(1, 1, RATE, 16, &[1, 0, 2, 0, 3]);
        // Half a sample at the end is no sample.
        assert_eq!(read(&good, 0), Ok(vec![1, 2]));
        for (length, why) in [(0, "the file ends early"), (30, "the file ends early")] {
            assert_eq!(read(&good[..length], 0), Err(Unread::Broken(why)));
        }
        assert_eq!(read(b"ID3 something else", 0), Err(Unread::Other));
        // GSM and ADPCM are codings for a decoder.
        assert_eq!(read(&wav(0x31, 1, RATE, 16, &[]), 0), Err(Unread::Other));
        for file in [
            wav(1, 0, RATE, 16, &[]),
            wav(1, 33, RATE, 16, &[]),
            wav(1, 1, 5, 16, &[]),
            wav(1, 1, u32::MAX / 2, 16, &[]),
        ] {
            assert_eq!(read(&file, 0), Err(Unread::Broken("an impossible format")));
        }
        // Lengths a cut-off recorder leaves behind.
        for length in [0, u32::MAX] {
            let mut file = good.clone();
            let at = file.len() - 9;
            file[at..at + 4].copy_from_slice(&length.to_le_bytes());
            assert_eq!(read(&file, 0), Ok(vec![1, 2]));
        }
        let mut past = good.clone();
        past[16..20].copy_from_slice(&9_999u32.to_le_bytes());
        assert_eq!(
            read(&past, 0),
            Err(Unread::Broken("a part reaches past the end"))
        );
    }
}
