//! Compressed sound (MP3, AAC, ALAC, Vorbis, Opus, FLAC, AIFF, coded WAV): one minute of it as
//! 16-bit samples, 16,000 a second, one channel, by decoders written in Rust. It runs in the
//! bounded helper only: the file is a stranger's.
use crate::{MINUTE, plant, sound::MAX_DECODED_BYTES, wav::Curve};
use std::io::{self, Read, Seek, SeekFrom};
use symphonia::core::{
    audio::GenericAudioBufferRef,
    codecs::{
        audio::{
            AudioCodecParameters, AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_AAC,
        },
        registry::CodecRegistry,
    },
    common::Limit,
    errors::Error,
    formats::{FormatOptions, FormatReader, probe::Hint},
    io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions,
    units::TimeBase,
};

/// What the file gives.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Packed {
    /// The minute. Not whole where another decoder can give more: the upper tones of HE-AAC,
    /// damaged pieces, or what comes after the recording changes its form.
    Samples { samples: Vec<i16>, whole: bool },
    /// A coding nothing here decodes.
    Other,
    /// It breaks its own form.
    Damaged(&'static str),
    /// Its bytes could not be read now.
    Io(String),
}

/// Before the minute, so that a decoder that builds on what came before has found its way:
/// Opus asks for 0.08 s, MP3 keeps up to 9 pieces of 0.026 s.
const RUN_UP: f64 = 0.5;
/// Pieces of sound this near to each other follow on without a gap; some files count time in
/// thousandths of a second.
const NEAR: f64 = 0.05;
/// A picture or a long text in the file is not kept.
const TAG_BYTES: usize = 1 << 16;
/// AAC with this many samples a second or fewer can hold tones above them that are written apart.
const DOUBLED: u32 = 24_000;
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;
const MAX_CHANNELS: usize = 32;

/// The helper's file, as the library wants it, from where the sound begins.
struct Source<'a, T> {
    file: &'a mut T,
    skip: u64,
    length: u64,
}
impl<T: Read> Read for Source<'_, T> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.file.read(to)
    }
}
impl<T: Seek> Seek for Source<'_, T> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(at) => SeekFrom::Start(at.saturating_add(self.skip)),
            to => to,
        };
        let at = self.file.seek(to)?;
        at.checked_sub(self.skip)
            .ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}
impl<T: Read + Seek + Send + Sync> MediaSource for Source<'_, T> {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.length)
    }
}

/// The samples of one minute (from 0): none after the end.
pub(crate) fn minute<T: Read + Seek + Send + Sync>(file: &mut T, minute: u32) -> Packed {
    read(file, minute).unwrap_or_else(|error| match error {
        Error::Unsupported(_) => Packed::Other,
        Error::IoError(e) if e.kind() != io::ErrorKind::UnexpectedEof => Packed::Io(e.to_string()),
        _ => Packed::Damaged("the recording is damaged"),
    })
}

fn read<T: Read + Seek + Send + Sync>(file: &mut T, minute: u32) -> Result<Packed, Error> {
    let length = file.seek(SeekFrom::End(0))?;
    if length > MAX_DECODED_BYTES {
        return Ok(Packed::Other);
    }
    Open::new(file, length)?.minute(minute)
}

/// How long the tags before the sound are (ID3v2). Their picture can be larger than the stretch
/// in which the library looks for a beginning, and nothing here wants what they say.
fn tags(file: &mut (impl Read + Seek)) -> io::Result<u64> {
    let mut skip = 0u64;
    // A file can be nothing but tags.
    for _ in 0..16 {
        file.seek(SeekFrom::Start(skip))?;
        let mut head = Vec::new();
        file.by_ref().take(10).read_to_end(&mut head)?;
        let [b'I', b'D', b'3', _, _, flags, size @ ..] = head.as_slice() else {
            break;
        };
        if size.len() < 4 || size.iter().any(|b| *b > 127) {
            break;
        }
        let size = size.iter().fold(0, |all, b| all << 7 | u64::from(*b));
        skip += 10 + size + if flags & 0x10 != 0 { 10 } else { 0 };
    }
    Ok(skip)
}

/// Whether an MPEG-4 file ends inside one of its parts. The library then ends it as if it were
/// whole, without the sound of that part.
fn ends_inside(file: &mut (impl Read + Seek), mut at: u64, length: u64) -> io::Result<bool> {
    // An hour in pieces of a tenth of a second has 72,000 parts.
    for _ in 0..1 << 20 {
        if at >= length {
            return Ok(at > length);
        }
        file.seek(SeekFrom::Start(at))?;
        let mut head = Vec::new();
        file.by_ref().take(16).read_to_end(&mut head)?;
        let Some((short, rest)) = head.split_first_chunk() else {
            return Ok(true);
        };
        let size = match u32::from_be_bytes(*short) {
            // To the end of the file.
            0 => return Ok(false),
            1 => rest
                .get(4..)
                .and_then(|long| Some(u64::from_be_bytes(*long.first_chunk()?))),
            size => Some(size.into()),
        };
        let Some(size) = size.filter(|size| *size >= 8) else {
            return Ok(true);
        };
        at = at.saturating_add(size);
    }
    Ok(true)
}

/// What an MPEG-4 file can begin with. Most begin with the first.
const PARTS: [&[u8]; 7] = [
    b"ftyp", b"styp", b"free", b"skip", b"wide", b"moov", b"mdat",
];

/// Forms known here only by their beginning: Windows Media, the voice notes of old telephones,
/// Matroska and Apple's own.
const FOREIGN: [&[u8]; 4] = [b"\x30\x26\xb2\x75", b"#!AMR", b"\x1a\x45\xdf\xa3", b"caff"];

fn begins(file: &mut (impl Read + Seek), at: u64) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    file.seek(SeekFrom::Start(at))?;
    file.take(36).read_to_end(&mut head)?;
    Ok(head)
}

struct Open<'a> {
    format: Box<dyn FormatReader + 'a>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: TimeBase,
    /// What the file says at its beginning.
    rate: Option<u32>,
    whole: bool,
    /// It ends in the middle of one of its parts.
    cut: bool,
}

impl<'a> Open<'a> {
    fn new<T: Read + Seek + Send + Sync>(file: &'a mut T, length: u64) -> Result<Self, Error> {
        let head = begins(file, 0)?;
        // Speex, of older telephone and voice programs, stands in Ogg as Vorbis and Opus do.
        let speex = head.starts_with(b"OggS") && head.get(28..36) == Some(b"Speex   ");
        if speex || FOREIGN.iter().any(|form| head.starts_with(form)) {
            return Err(Error::Unsupported("a form of its own"));
        }
        // A WAV file the library does not take is one of another coding, as of old telephones.
        let riff = head.starts_with(b"RIFF");
        let skip = tags(file)?;
        let first = begins(file, skip)?;
        let mpeg = PARTS.iter().any(|part| first.get(4..8) == Some(part));
        let cut = mpeg && ends_inside(file, skip, length)? && !plant("listen-cut-called-whole");
        file.seek(SeekFrom::Start(skip))?;
        let length = length.saturating_sub(skip);
        let source = Source { file, skip, length };
        let source = MediaSourceStream::new(Box::new(source), Default::default());
        let small = Limit::Maximum(TAG_BYTES);
        let tags = MetadataOptions::default()
            .limit_tag_bytes(small)
            .limit_visual_bytes(small);
        let probe = symphonia::default::get_probe();
        let format = probe.probe(&Hint::new(), source, FormatOptions::default(), tags);
        let format = format.map_err(|e| match e {
            Error::Unsupported(why) if !riff => Error::DecodeError(why),
            e => e,
        })?;
        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_audio_decoder::<symphonia_opus::OpusDecoder>();
        let mut error = Error::Unsupported("no sound");
        // The first that can be heard; a film or a cover may come before it.
        for track in format.tracks() {
            let Some(known) = track.codec_params.as_ref().and_then(|p| p.audio()) else {
                continue;
            };
            let (known, whole) = plainly(known);
            // What the coder put before the sound is left out here, by the times. What it put
            // after it stays: its word on the end is wrong where recordings are joined.
            let options = AudioDecoderOptions::default().gapless(false);
            match codecs.make_audio_decoder(&known, &options) {
                Ok(decoder) => {
                    let rate = known.sample_rate.and_then(TimeBase::try_from_recip);
                    let base = track.time_base.or(rate);
                    let base = base.ok_or(Error::DecodeError("no measure of time"))?;
                    let track = track.id;
                    return Ok(Self {
                        format,
                        decoder,
                        track,
                        base,
                        rate: known.sample_rate,
                        whole: whole && !cut,
                        cut,
                    });
                }
                Err(e) => error = e,
            }
        }
        Err(error)
    }

    fn at(&self, ts: i64) -> f64 {
        ts as f64 * f64::from(self.base.numer.get()) / f64::from(self.base.denom.get())
    }

    /// The file is walked from its start, piece by piece, and only what the minute needs is decoded.
    /// Its own word on how long it is, and the library's jumps built on that, end some recordings
    /// early and misplace others.
    fn minute(mut self, minute: u32) -> Result<Packed, Error> {
        let begin = f64::from(minute) * 60.0;
        let mut made: Option<Made> = None;
        // Where the first piece stands: a stream recorded from its middle does not begin at 0.
        let mut start = None;
        let mut bad = None;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => break,
                // Another recording is joined on, with a time of its own.
                Err(Error::ResetRequired) => {
                    self.whole = false;
                    break;
                }
                Err(Error::IoError(e)) if e.kind() != io::ErrorKind::UnexpectedEof => {
                    return Err(Error::IoError(e));
                }
                Err(e) if start.is_none() => return Err(e),
                // What came before the place where the file is cut off counts.
                Err(Error::IoError(_)) => break,
                Err(_) => {
                    self.whole = false;
                    break;
                }
            };
            if packet.track_id != self.track {
                continue;
            }
            let at = self.at(packet.pts.get());
            let at = at
                - *start.get_or_insert(if plant("listen-late-start") {
                    0.0
                } else {
                    at.max(0.0)
                });
            if at < begin - 2.0 * RUN_UP {
                continue;
            }
            let sound = match self.decoder.decode(&packet) {
                Ok(sound) => sound,
                Err(Error::ResetRequired) => {
                    self.whole = false;
                    break;
                }
                Err(e) => {
                    if at >= begin {
                        bad = Some(e);
                    }
                    continue;
                }
            };
            let (rate, channels) = (sound.spec().rate(), sound.spec().channels().count());
            if !RATES.contains(&rate) || !(1..=MAX_CHANNELS).contains(&channels) {
                return Err(Error::DecodeError("an impossible form"));
            }
            // Its form changed before this minute, and its times with it.
            self.whole &= self.rate == Some(rate);
            let made = made.get_or_insert_with(|| Made::new(rate, minute));
            if made.rate != rate {
                self.whole = false;
                break;
            }
            if made.take(&sound, channels, at) {
                break;
            }
        }
        self.whole &= bad.is_none();
        let samples = made.map(|made| made.samples()).unwrap_or_default();
        match bad {
            // Not its end: later minutes can be good.
            Some(error) if samples.is_empty() => Err(error),
            None if samples.is_empty() && minute == 0 && self.cut => {
                Err(Error::DecodeError("cut off before its sound"))
            }
            _ => Ok(Packed::Samples {
                samples,
                whole: self.whole,
            }),
        }
    }
}

/// The minute as it comes, at the file's own number of samples a second.
struct Made {
    rate: u32,
    curve: Curve,
    /// The minute's first of our samples, and what of theirs it is made from.
    first: u64,
    from: i64,
    to: i64,
    mono: Vec<f32>,
    /// Where the piece after the last one begins.
    next: Option<i64>,
    block: Vec<f32>,
}

impl Made {
    fn new(rate: u32, minute: u32) -> Self {
        let curve = Curve::new(rate);
        let first = u64::from(minute) * MINUTE as u64;
        let (from, to) = curve.span(first, MINUTE as u64);
        Self {
            rate,
            curve,
            first,
            from: from as i64,
            to: to as i64,
            mono: Vec::new(),
            next: None,
            block: Vec::new(),
        }
    }

    /// A piece that begins at this second. True: the minute is full.
    fn take(&mut self, sound: &GenericAudioBufferRef<'_>, channels: usize, at: f64) -> bool {
        let mut begin = (at * f64::from(self.rate)).round() as i64;
        if let Some(next) = self.next
            && (begin.abs_diff(next) as f64) < NEAR * f64::from(self.rate)
        {
            begin = next;
        }
        self.next = Some(begin.saturating_add(sound.frames() as i64));
        self.block.resize(sound.samples_interleaved(), 0.0);
        sound.copy_to_slice_interleaved(&mut self.block);
        for (i, frame) in self.block.chunks_exact(channels).enumerate() {
            let n = begin.saturating_add(i as i64);
            if n < self.from {
                continue;
            }
            if n >= self.to {
                break;
            }
            let n = (n - self.from) as usize;
            if self.mono.len() <= n {
                self.mono.resize(n + 1, 0.0);
            }
            let value = frame.iter().sum::<f32>() / channels as f32;
            self.mono[n] = if value.is_finite() { value } else { 0.0 };
        }
        begin.saturating_add(sound.frames() as i64) >= self.to
    }

    fn samples(self) -> Vec<i16> {
        let there = self.from as u64 + self.mono.len() as u64;
        self.curve
            .samples(&self.mono, self.from as u64, there, self.first)
    }
}

/// HE-AAC is plain AAC with half the samples and the upper tones written apart. Speech needs only
/// the plain part, and that is all the decoder here knows. False: there may be more to it.
fn plainly(known: &AudioCodecParameters) -> (AudioCodecParameters, bool) {
    let mut known = known.clone();
    if known.codec != CODEC_ID_AAC {
        return (known, true);
    }
    if let Some((plain, rate)) = known.extra_data.as_deref().and_then(inner) {
        known.with_extra_data(plain.into()).with_sample_rate(rate);
        return (known, false);
    }
    let whole = known.sample_rate.is_some_and(|rate| rate > DOUBLED);
    (known, whole)
}

/// The description of the plain part inside that of HE-AAC (ISO 14496-3, AudioSpecificConfig).
fn inner(described: &[u8]) -> Option<([u8; 2], u32)> {
    const RATE_OF: [u32; 13] = [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ];
    const LOW: u32 = 2;
    const UPPER: u32 = 5;
    const STEREO: u32 = 29;
    let all = described
        .iter()
        .take(8)
        .fold(0u64, |all, &b| all << 8 | u64::from(b));
    let have = described.len().min(8) as u32 * 8;
    let mut read = 0;
    let mut bits = |n: u32| {
        read += n;
        Some((all >> have.checked_sub(read)?) as u32 & ((1 << n) - 1))
    };
    let kind = bits(5)?;
    if kind != UPPER && kind != STEREO {
        return None;
    }
    let (rate, channels, _doubled) = (bits(4)?, bits(4)?, bits(4)?);
    // Pieces of 960 samples stay refused.
    if bits(5)? != LOW || bits(1)? != 0 {
        return None;
    }
    let plain = LOW << 11 | rate << 7 | channels << 3;
    Some(((plain as u16).to_be_bytes(), *RATE_OF.get(rate as usize)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;
    use std::io::Cursor;

    const MP3: &[u8] = include_bytes!("sounds/mp3.mp3");
    const M4A: &[u8] = include_bytes!("sounds/aac.m4a");
    const FLAC: &[u8] = include_bytes!("sounds/flac.flac");
    const ADPCM: &[u8] = include_bytes!("sounds/adpcm.wav");
    const OPUS: &[u8] = include_bytes!("sounds/opus.opus");

    fn read(file: &[u8], n: u32) -> Packed {
        minute(&mut Cursor::new(file), n)
    }

    fn samples(file: &[u8], n: u32) -> Vec<i16> {
        let Packed::Samples { samples, whole } = read(file, n) else {
            panic!("not read")
        };
        assert_eq!(whole, file != M4A);
        samples
    }

    /// The second at which the tone begins and that at which it ends.
    fn tone(samples: &[i16]) -> (f64, f64) {
        let loud = |v: &i16| v.unsigned_abs() > 4_000;
        let at = |n: Option<usize>| n.unwrap() as f64 / f64::from(RATE);
        (
            at(samples.iter().position(loud)),
            at(samples.iter().rposition(loud)),
        )
    }

    /// One tone lies across the end of the first minute in each of them.
    #[test]
    fn every_kind_gives_its_minutes_joined_without_a_gap() {
        for (kind, file) in [
            ("mp3", MP3),
            ("m4a", M4A),
            ("vorbis", include_bytes!("sounds/vorbis.ogg")),
            ("opus", OPUS),
            ("flac", FLAC),
            ("adpcm", ADPCM),
        ] {
            let (first, second) = (samples(file, 0), samples(file, 1));
            assert_eq!(first.len(), MINUTE, "{kind}");
            let rest = second.len() as f64 / f64::from(RATE);
            assert!((1.95..2.3).contains(&rest), "{kind}: {rest} s");
            let near = |a: f64, b: f64| (a - b).abs() < 0.1;
            let (begins, ends) = tone(&first);
            assert!(near(begins, 59.5) && ends > 59.99, "{kind}: {begins}");
            let (begins, ends) = tone(&second);
            assert!(begins < 0.01 && near(ends, 0.5), "{kind}: {ends}");
            // 440 waves a second, also where the minutes meet: no sample is lost or there twice.
            let join: Vec<_> = first[MINUTE - 1_600..]
                .iter()
                .chain(&second[..1_600])
                .collect();
            let up: Vec<_> = join
                .windows(2)
                .enumerate()
                .filter(|(_, w)| *w[0] < 0 && *w[1] >= 0)
                .map(|(n, _)| n)
                .collect();
            let wave = f64::from(RATE) / 440.0;
            assert!(
                up.windows(2)
                    .all(|w| ((w[1] - w[0]) as f64 - wave).abs() < 1.7),
                "{kind}: {up:?}"
            );
            assert_eq!(samples(file, 2), [], "{kind}");
            assert_eq!(samples(file, 9), [], "{kind}");
        }
        let (begins, ends) = tone(&samples(include_bytes!("sounds/alac.m4a"), 0));
        assert!((begins - 0.5).abs() < 0.1 && (ends - 1.5).abs() < 0.1);
    }

    /// With few samples it may be HE-AAC, whose upper tones are written apart.
    #[test]
    fn aac_that_may_hold_more_says_so() {
        let file = include_bytes!("sounds/aac.aac");
        let Packed::Samples { samples, whole } = read(file, 0) else {
            panic!()
        };
        assert_eq!((samples.len(), whole), (MINUTE, false));
    }

    #[test]
    fn what_a_file_says_of_its_length_is_not_believed() {
        // FLAC: 5 s; the count stands in 36 bits after the first 21 bytes and a half.
        let mut short = FLAC.to_vec();
        short[21] &= 0xf0;
        short[22..26].copy_from_slice(&(5 * RATE).to_be_bytes());
        assert_eq!(samples(&short, 1), samples(FLAC, 1));
        // MP3 with the count of its first part, another joined on.
        let joined = [MP3, MP3].concat();
        assert_eq!(tone(&samples(&joined, 1)).0, tone(&samples(MP3, 1)).0);
        assert_eq!(samples(&joined, 1).len(), MINUTE);
        assert!(samples(&joined, 2).len() < 6 * RATE as usize);
    }

    #[test]
    fn a_recording_cut_off_gives_what_is_there() {
        for file in [MP3, FLAC, OPUS] {
            let there = samples(&file[..file.len() / 2], 0).len();
            assert!((RATE as usize..MINUTE).contains(&there), "{there}");
        }
        // Its table of contents stands at the end.
        assert!(matches!(read(&M4A[..M4A.len() / 2], 0), Packed::Damaged(_)));
    }

    /// As recorders write that keep what they have when the battery goes: ten seconds in pieces
    /// of four.
    #[test]
    fn a_recording_in_pieces_that_ends_inside_one_is_not_whole() {
        let file = include_bytes!("sounds/pieces.m4a");
        let whole = |file: &[u8]| match read(file, 0) {
            Packed::Samples { samples, whole } => (samples.len() / RATE as usize, whole),
            other => panic!("{other:?}"),
        };
        assert_eq!(whole(file), (10, true));
        let mut pieces = (0..file.len()).filter(|at| file[*at..].starts_with(b"moof"));
        let (_, second, third) = (pieces.next(), pieces.next(), pieces.next());
        assert_eq!(whole(&file[..third.unwrap() - 14]), (4, false));
        // Also with something before its usual beginning: tags, or an empty part made of the
        // last bytes of the first one, so that everything after it stays where it was.
        let first = file[3];
        let shorter = [&[0, 0, 0, 8], &b"free\0\0\0"[..], &[first - 8], &file[4..]].concat();
        let shorter = [&shorter[..usize::from(first)], &file[first.into()..]].concat();
        let tagged = [b"ID3\x04\0\0\0\0\0\x02\0\0", &file[..]].concat();
        for (file, more) in [(shorter, 0), (tagged, 12)] {
            assert_eq!(whole(&file), (10, true));
            assert_eq!(whole(&file[..more + third.unwrap() - 14]), (4, false));
        }
        // Its first piece is not there whole: nothing to hear is no silence.
        assert!(matches!(
            read(&file[..second.unwrap() - 14], 0),
            Packed::Damaged(_)
        ));
    }

    #[test]
    fn joined_recordings_of_another_form_are_not_whole() {
        let two = [include_bytes!("tone.opus"), OPUS].concat();
        let Packed::Samples { samples, whole } = read(&two, 0) else {
            panic!()
        };
        assert!(!whole && samples.len().abs_diff(3 * RATE as usize) < 1_000);
    }

    /// The same Ogg file three hours later, as a stream recorded from its middle has it.
    fn late(file: &[u8]) -> Vec<u8> {
        let mut all = file.to_vec();
        let mut page = 0;
        while page < all.len() {
            let parts = usize::from(all[page + 26]);
            let body: usize = all[page + 27..][..parts]
                .iter()
                .map(|n| usize::from(*n))
                .sum();
            let page_bytes = &mut all[page..page + 27 + parts + body];
            let at = u64::from_le_bytes(page_bytes[6..14].try_into().unwrap());
            if at > 0 {
                page_bytes[6..14].copy_from_slice(&(at + 3 * 3_600 * 48_000).to_le_bytes());
            }
            page_bytes[22..26].fill(0);
            let sum = page_bytes.iter().fold(0u32, |sum, byte| {
                (0..8).fold(sum ^ u32::from(*byte) << 24, |sum, _| {
                    (sum << 1) ^ if sum >> 31 == 1 { 0x04c1_1db7 } else { 0 }
                })
            });
            page_bytes[22..26].copy_from_slice(&sum.to_le_bytes());
            page += 27 + parts + body;
        }
        all
    }

    #[test]
    fn a_stream_that_does_not_begin_at_0_is_heard_from_its_beginning() {
        let late = late(OPUS);
        let (first, second) = (samples(&late, 0), samples(&late, 1));
        assert_eq!(first.len(), MINUTE);
        assert!((tone(&first).0 - 59.5).abs() < 0.1);
        assert!((tone(&second).1 - 0.5).abs() < 0.1);
    }

    /// The picture on a record can be larger than the sound.
    #[test]
    fn a_large_cover_before_the_sound_is_passed_over() {
        let size = 30u32 << 20;
        let frame = size - 10;
        let seven = |n: u32| [n >> 21 & 127, n >> 14 & 127, n >> 7 & 127, n & 127].map(|b| b as u8);
        let mut file = b"ID3\x04\0\0".to_vec();
        file.extend(seven(size));
        file.extend(b"APIC");
        file.extend(seven(frame));
        file.extend(b"\0\0\0image/png\0\x03\0");
        file.resize(10 + size as usize, 7);
        file.extend(MP3);
        assert_eq!(samples(&file, 1), samples(MP3, 1));
    }

    #[test]
    fn another_coding_and_a_file_that_is_no_recording_differ() {
        assert_eq!(read(include_bytes!("sounds/old.wma"), 0), Packed::Other);
        assert_eq!(read(b"#!AMR\nabc", 0), Packed::Other);
        // The number of the coding in the WAV file: GSM of old telephones.
        let mut gsm = ADPCM.to_vec();
        gsm[20] = 0x31;
        assert_eq!(read(&gsm, 0), Packed::Other);
        assert_eq!(read(include_bytes!("sounds/speex.ogg"), 0), Packed::Other);
        for bad in [&b"not a sound"[..], b"", b"OggS", &[0xff; 4_000]] {
            assert!(matches!(read(bad, 0), Packed::Damaged(_)), "{bad:?}");
        }
    }

    #[test]
    fn he_aac_is_described_by_its_plain_part() {
        // 24,000 doubled to 48,000, two channels; then with one channel made into two.
        assert_eq!(
            inner(&[0x2b, 0x11, 0x88, 0x00]),
            Some(([0x13, 0x10], 24_000))
        );
        assert_eq!(
            inner(&[0xeb, 0x09, 0x88, 0x00]),
            Some(([0x13, 0x08], 24_000))
        );
        assert_eq!(inner(&[0x11, 0x90]), None, "plain AAC");
        assert_eq!(inner(&[0x2b, 0x11, 0x8c, 0x00]), None, "pieces of 960");
        assert_eq!(inner(&[0x2b]), None);
        assert_eq!(inner(&[]), None);
    }
}
