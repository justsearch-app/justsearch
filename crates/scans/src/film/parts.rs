//! Videos on Windows: the system's own media parts in this program's closed-off helper, the one that
//! plays them too (`crate::playing`), hand out one uncompressed picture.
use super::{NO_PICTURE, UNKNOWN_SECONDS, moment};
use crate::{
    photo::Unread,
    playing::{self, Failed, Source},
};
use std::{
    ffi::OsStr,
    fs::File,
    path::Path,
    time::{Duration, Instant},
};

const REFUSED: &str = "Windows cannot read this video";
const NO_PARTS: &str = "no media parts on this platform";

/// Why this system can take no frames from videos: some editions come without the parts.
pub fn lacks() -> Option<String> {
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let part = Path::new(&system).join(r"System32\mfreadwrite.dll");
    (!part.exists()).then(|| NO_PARTS.into())
}

/// A video opened by the system's parts.
pub(crate) struct Film {
    source: Source,
    pub(crate) seconds: f64,
}

impl Film {
    /// What the video says of itself. `reader` is this program's reader.
    pub(crate) fn open(
        file: &File,
        reader: &OsStr,
        stop: &dyn Fn(Duration) -> bool,
    ) -> Result<Self, Unread> {
        if stop(Duration::ZERO) {
            return Err(Unread::Timeout);
        }
        let source = Source {
            file: file
                .try_clone()
                .map_err(|e| Unread::NoReader(e.to_string()))?,
            helper: reader.into(),
        };
        let begun = Instant::now();
        // A sound nothing here reads hides none of its pictures.
        let (about, _) = playing::told(&source).map_err(|why| unread(why, begun))?;
        if !about.pictures {
            return Err(Unread::Refused(NO_PICTURE.into()));
        }
        Ok(Self {
            source,
            seconds: about.seconds.unwrap_or(UNKNOWN_SECONDS),
        })
    }

    /// Frame `n` (from 1) as an uncompressed picture file: upright, in the shape it is played in.
    /// It has `playing::POINTS` pixels at most, whatever more is allowed.
    pub(crate) fn picture(
        &self,
        n: u32,
        pixels: u64,
        most: u64,
        _time: Duration,
        stop: &dyn Fn(Duration) -> bool,
    ) -> Result<Vec<u8>, Unread> {
        let stopped = || stop(Duration::ZERO);
        let (at, begun) = (moment(self.seconds, n), Instant::now());
        let (w, h, rgb) = playing::still(&self.source, at, &stopped).map_err(|why| {
            if stopped() {
                Unread::Timeout
            } else {
                unread(why, begun)
            }
        })?;
        let head = format!("P6\n{w} {h}\n255\n").into_bytes();
        if u64::from(w) * u64::from(h) > pixels || (head.len() + rgb.len()) as u64 > most {
            return Err(Unread::Refused("too large".into()));
        }
        Ok([head, rgb].concat())
    }
}

/// A drive that is slow today is no fault of the file.
fn unread(why: Failed, begun: Instant) -> Unread {
    match why {
        Failed::Refused if begun.elapsed() >= playing::PATIENCE => Unread::Timeout,
        Failed::Lacks(why) => Unread::NoReader(why),
        Failed::Open => Unread::NoReader("its reader cannot be closed off".into()),
        Failed::Refused => Unread::Refused(REFUSED.into()),
    }
}
