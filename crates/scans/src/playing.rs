//! A video or recording as it is played: plain pictures and plain sound from any second on, one
//! part after the other. Programs that are sealed off read the file and hand out bare samples: on
//! Linux the system's `ffmpeg` (`sealed`), on Windows this program over the system's own media
//! parts (`parts`). What makes small pictures of the samples never sees the file. So nothing the
//! file could have written reaches the window: what comes out of it is colours and loudness,
//! whatever its bytes are.
use crate::photo::Unread;
use jsr_sys::ReaderChild;
use std::{
    fs::File,
    io::{BufReader, Read},
    path::PathBuf,
    sync::mpsc::{Receiver, RecvTimeoutError, sync_channel},
    time::{Duration, Instant},
};

#[cfg(windows)]
mod parts;
#[cfg(any(windows, test))]
mod picture;
#[cfg(not(windows))]
mod sealed;
#[cfg(any(windows, test))]
mod steady;
#[cfg(windows)]
use parts as system;
#[cfg(windows)]
pub use parts::helper;
#[cfg(not(windows))]
use sealed as system;

#[cfg(windows)]
pub(crate) use parts::told;
pub use system::{about, still};

/// The open file, and this program's reader (`jsr`), which plays it on Windows.
pub struct Source {
    pub file: File,
    pub helper: PathBuf,
}

/// Pictures a second, whatever the file has.
pub const PICTURES: u32 = 30;
/// Samples a second, for the left and the right ear in turn, two bytes each.
pub const RATE: u32 = 48_000;
/// Parts a second. The first one is what a person waits for after pressing Play.
pub const PARTS: u32 = 2;
const SOUND_BYTES: usize = (RATE / PARTS) as usize * 4;
const PART_PICTURES: usize = (PICTURES / PARTS) as usize;
/// Points of one picture at most: as many as 1280 x 720.
pub const POINTS: u64 = 1280 * 720;
/// A part that takes longer than this never comes.
pub(crate) const PATIENCE: Duration = Duration::from_secs(20);
const PROBE: Duration = Duration::from_secs(25);

/// What a file says of itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    /// None where the file does not say it, as some that a browser recorded.
    pub seconds: Option<f64>,
    pub pictures: bool,
    pub sound: bool,
}

/// Why it can't be played.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// Something this computer lacks; in words.
    Lacks(String),
    /// Its reader can't be sealed off here, so it isn't started.
    Open,
    Refused,
}
impl From<Unread> for Failed {
    fn from(why: Unread) -> Self {
        match why {
            Unread::NoReader(why) => Self::Lacks(why),
            _ => Self::Refused,
        }
    }
}

fn described(said: &str) -> About {
    let value = |name: &str| {
        said.lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .map(|value| value.trim_matches('"'))
    };
    let mut about = About {
        seconds: value("format.duration")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|s| s.is_finite() && *s > 0.0),
        pictures: false,
        sound: false,
    };
    for n in 0.. {
        let stream = format!("streams.stream.{n}.");
        match value(&format!("{stream}codec_type")) {
            // The cover of a song is no video.
            Some("video") => {
                about.pictures |= value(&format!("{stream}disposition.attached_pic")) != Some("1");
            }
            Some("audio") => about.sound = true,
            Some(_) => {}
            None => break,
        }
    }
    about
}

/// One picture: its width, its height and three bytes for each point.
pub type Still = (u32, u32, Vec<u8>);

/// An uncompressed picture file, taken only if it is exactly what was asked for.
fn plain(mut bytes: Vec<u8>) -> Option<Still> {
    let (mut size, mut at) = ([0; 3], 3);
    if !bytes.starts_with(b"P6\n") {
        return None;
    }
    for (n, end) in b" \n\n".iter().copied().enumerate() {
        let digits = bytes[at..].iter().take(8).position(|&b| b == end)?;
        size[n] = std::str::from_utf8(&bytes[at..at + digits])
            .ok()?
            .parse::<u32>()
            .ok()?;
        at += digits + 1;
    }
    let [w, h, 255] = size else { return None };
    let points = u64::from(w) * u64::from(h);
    let right = points > 0 && points <= POINTS && bytes.len() as u64 - at as u64 == points * 3;
    right.then(|| {
        bytes.drain(..at);
        (w, h, bytes)
    })
}

/// A size in which it is played, not much larger than its picture is seen: `wide` dots of the screen.
/// In steps, and even both ways, as the pictures that move need it.
pub fn seen((w, h): (u32, u32), wide: u32) -> (u32, u32) {
    const STEPS: u32 = 8;
    let step = (1..STEPS).find(|n| w * n / STEPS >= wide).unwrap_or(STEPS);
    let part = |side: u32| {
        if step == STEPS {
            side
        } else {
            (side * step / STEPS / 2 * 2).max(2)
        }
    };
    (part(w), part(h))
}

/// Half a second of a file. The end of it is a part without anything.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// Finished pictures (JPEG), each shown for one `PICTURES`th of a second.
    pub pictures: Vec<Vec<u8>>,
    /// See `RATE`.
    pub sound: Vec<u8>,
}

/// A file being played. It is read as fast as its parts are taken, and a little ahead; where
/// nobody takes any, its programs stand still. They end with it.
pub struct Playing {
    programs: Vec<ReaderChild>,
    pictures: Option<Receiver<Vec<Vec<u8>>>>,
    sound: Option<Receiver<Vec<u8>>>,
}

impl Playing {
    /// From this second on. `size` is that of a `still` of the same file, for a video.
    pub fn start(
        source: &Source,
        second: f64,
        size: Option<(u32, u32)>,
        sound: bool,
    ) -> Result<Self, String> {
        let mut playing = Self {
            programs: Vec::new(),
            pictures: None,
            sound: None,
        };
        system::start(&mut playing, source, second, size, sound)?;
        Ok(playing)
    }

    /// The next part. None if it did not come in time, or `stop` says that nobody waits any more.
    pub fn next(&self, stop: &dyn Fn() -> bool) -> Option<Part> {
        let end = Instant::now() + PATIENCE;
        Some(Part {
            pictures: taken(self.pictures.as_ref(), end, stop)?,
            sound: taken(self.sound.as_ref(), end, stop)?,
        })
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        for child in &mut self.programs {
            let _ = child.kill();
        }
        for child in &mut self.programs {
            let _ = child.wait();
        }
    }
}

/// What a program hands out.
type Output = Box<dyn Read + Send>;

/// Half a second of finished pictures, or what is left of them. `from` hands out bare ones of this
/// size: the brightness of each point, then their blue and their red at half the size.
fn drawn(from: Output, (w, h): (u32, u32)) -> Result<Receiver<Vec<Vec<u8>>>, String> {
    let mut one = vec![0; w as usize * h as usize / 2 * 3];
    ahead(from, move |from| {
        let mut all = Vec::new();
        while all.len() < PART_PICTURES && from.read_exact(&mut one).is_ok() {
            all.push(jsr_pictures::jpeg_of(&one, w, h)?);
        }
        (!all.is_empty()).then_some(all)
    })
}

/// Half a second of sound, or what is left of it.
fn heard(from: &mut BufReader<Output>) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    from.take(SOUND_BYTES as u64).read_to_end(&mut all).ok()?;
    all.truncate(all.len() / 4 * 4);
    (!all.is_empty()).then_some(all)
}

/// Reads two parts ahead on a thread of its own, which ends with the program or its listener.
fn ahead<T: Send + 'static>(
    from: Output,
    mut next: impl FnMut(&mut BufReader<Output>) -> Option<T> + Send + 'static,
) -> Result<Receiver<T>, String> {
    let (send, receive) = sync_channel(2);
    std::thread::Builder::new()
        .name("playing".into())
        .spawn(move || {
            let mut from = BufReader::with_capacity(1 << 16, from);
            while let Some(part) = next(&mut from) {
                if send.send(part).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(receive)
}

/// What came of one of the two; nothing where it is over.
fn taken<T: Default>(
    from: Option<&Receiver<T>>,
    end: Instant,
    stop: &dyn Fn() -> bool,
) -> Option<T> {
    let Some(from) = from else {
        return Some(T::default());
    };
    loop {
        match from.recv_timeout(Duration::from_millis(50)) {
            Ok(part) => return Some(part),
            Err(RecvTimeoutError::Disconnected) => return Some(T::default()),
            Err(RecvTimeoutError::Timeout) if stop() || Instant::now() >= end => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_made_no_larger_than_it_is_seen_and_keeps_its_shape() {
        assert_eq!(seen((1280, 720), 300), (320, 180));
        assert_eq!(seen((1280, 720), 330), (480, 270));
        assert_eq!(seen((406, 720), 300), (304, 540));
        for wide in [1200, 1280, 9000, u32::MAX] {
            assert_eq!(seen((1280, 720), wide), (1280, 720));
        }
        assert_eq!(seen((2, 2), 0), (2, 2));
        assert_eq!(seen((64, 6), 0), (8, 2));
    }

    #[test]
    fn a_file_is_what_it_says_and_a_cover_is_no_video() {
        let song = "streams.stream.0.codec_type=\"audio\"\nstreams.stream.0.disposition.attached_pic=0\nstreams.stream.1.codec_type=\"video\"\nstreams.stream.1.disposition.attached_pic=1\nformat.duration=\"20.5\"\n";
        let about = described(song);
        assert_eq!(
            about,
            About {
                seconds: Some(20.5),
                pictures: false,
                sound: true
            }
        );
        let film = described(&song.replace("attached_pic=1", "attached_pic=0"));
        assert!(film.pictures && film.sound);
        for odd in ["N/A", "-3", "inf", "NaN", ""] {
            let said = song.replace("20.5", odd);
            assert_eq!(described(&said).seconds, None, "{odd}");
        }
        assert!(!described("").sound);
    }

    #[test]
    fn a_picture_is_taken_only_in_the_size_it_names() {
        let file = |head: &str, bytes: usize| [head.as_bytes(), &vec![7; bytes]].concat();
        assert_eq!(plain(file("P6\n2 1\n255\n", 6)), Some((2, 1, vec![7; 6])));
        for (head, bytes) in [
            ("P6\n2 1\n255\n", 5),
            ("P6\n2 1\n255\n", 7),
            ("P6\n0 1\n255\n", 0),
            ("P6\n4294967295 4294967295\n255\n", 3),
            ("P6\n9000000 1\n255\n", 27_000_000),
            ("P6\n2 1\n65535\n", 6),
            ("P5\n2 1\n255\n", 6),
            ("P6\n2", 0),
            ("", 0),
        ] {
            assert_eq!(plain(file(head, bytes)), None, "{head}");
        }
    }
}
