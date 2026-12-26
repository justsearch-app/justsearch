//! Videos: a few of their frames come from `ffmpeg`, where the person's system has it, sealed off
//! (`jsr_sys::sealed_over`). Nothing here decodes, ships or fetches a decoder, and a frame is only
//! read in the guarded drawing helper, like any picture. Their sound is left alone.
use crate::{cheap::run_bounded, photo::Unread};
use jsr_sys::INPUT;
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::File,
    path::Path,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// The kind of a video's drawing, and of its place in an index once it was looked at.
pub const KIND: &str = "video";
/// Frames taken of a video, whatever its length: the pages of its drawing.
pub const FRAMES: u32 = 4;
/// The largest video opened. Only its identity needs all of its bytes, once.
pub const MAX_BYTES: u64 = 4 << 30;
/// Why a video without anything to see has no frame.
pub const NO_PICTURE: &str = "this video has no picture";
/// Why a frame is missing on this system and may come on another.
pub const NO_DECODER: &str = "this computer has no program that decodes this video";
const REFUSED: &str = "the system's program cannot read this video";

/// Names of videos. `ts` is left out: far more files of that name are program text.
/// The endings of videos.
pub const NAMES: [&str; 13] = [
    "3gp", "avi", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "ogv", "webm", "wmv",
];
/// The containers it may open. Without this list a file could be a playlist of other files.
const FORMATS: &str = "asf,avi,matroska,mov,mpeg,mpegts,mpegvideo,ogg";

pub(crate) const FFMPEG: &str = "/usr/bin/ffmpeg";
pub(crate) const FFPROBE: &str = "/usr/bin/ffprobe";
/// As the photo programs'.
const MEMORY_BYTES: u64 = 4 << 30;
/// For one frame, which took 0.1 to 2 seconds. It is reached from the key frame before it.
const LEAST_TIME: Duration = Duration::from_secs(10);
const MOST_TIME: Duration = Duration::from_secs(30);
const PROBE_TIME: Duration = Duration::from_secs(10);
/// How long an answer that there is no decoder holds in a program that stays open.
const ASK_AGAIN: Duration = Duration::from_secs(60);
/// What the program says when it lacks the part for a coding, which another build may have.
const LACKS: &str = "no decoder found";
/// Some recordings made in a browser do not say how long they are. This is a guess.
pub const UNKNOWN_SECONDS: f64 = 8.0;
const ANSWER_BYTES: usize = 4096;

/// Whether a file with this name and size is a video that is looked at.
pub fn is_film(name: &[u8], size: u64) -> bool {
    let name = name.rsplit(|&b| b == b'/').next().unwrap_or(name);
    let Some(dot) = name.iter().rposition(|&b| b == b'.').filter(|&at| at > 0) else {
        return false;
    };
    let ending = String::from_utf8_lossy(&name[dot + 1..]).to_ascii_lowercase();
    NAMES.contains(&&*ending) && size > 0 && size <= MAX_BYTES
}

/// The second frame `n` (from 1) of a video this long stands at: in the middle of its share.
pub fn moment(seconds: f64, n: u32) -> f64 {
    seconds * f64::from(2 * n.max(1) - 1) / f64::from(2 * FRAMES)
}

type Known = Option<(Instant, Result<(), String>)>;
static DECODER: Mutex<Known> = Mutex::new(None);
/// Codings the program lacks the part for, so that a folder full of them is not tried in vain.
static LACKING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn decoder() -> Result<(), String> {
    let mut known = DECODER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((asked, answer)) = &*known
        && (answer.is_ok() || asked.elapsed() < ASK_AGAIN)
    {
        return answer.clone();
    }
    let answer = ask();
    *known = Some((Instant::now(), answer.clone()));
    answer
}

/// Whether the program works here at all: it must give back the first bytes of its own file as
/// a small picture.
fn ask() -> Result<(), String> {
    if let Some(why) = jsr_sys::sealing_lacks(&[FFMPEG, FFPROBE]) {
        return Err(why);
    }
    let own = File::open(FFMPEG).map_err(|e| format!("{FFMPEG}: {e}"))?;
    let raw = ["-f", "rawvideo", "-pixel_format", "rgb24", "-video_size"];
    let args = [&raw[..], &["16x16", "-i", INPUT], &PICTURE, &["pipe:1"]].concat();
    let most = 1024;
    match run(FFMPEG, &words(&args), &own, most, PROBE_TIME, &|_| false) {
        Ok(out) if out.starts_with(b"P6") && out.len() > 768 => Ok(()),
        Ok(_) => Err(format!("{FFMPEG}: no picture")),
        Err(Unread::NoReader(why)) => Err(why),
        Err(_) => Err(format!("{FFMPEG} does not work")),
    }
}

/// Whether this system can take frames from videos now.
pub fn available() -> bool {
    decoder().is_ok()
}

/// Why it cannot.
pub fn lacks() -> Option<String> {
    decoder().err()
}

pub(crate) fn words(words: &[&str]) -> Vec<OsString> {
    [&["-v", "error", "-threads", "1"], words]
        .concat()
        .iter()
        .map(OsString::from)
        .collect()
}
/// One uncompressed picture as the answer.
pub(crate) const PICTURE: [&str; 8] = [
    "-frames:v",
    "1",
    "-threads",
    "1",
    "-f",
    "image2pipe",
    "-c:v",
    "ppm",
];

/// A video opened by a program of the system.
pub(crate) struct Film {
    file: File,
    coding: String,
    pub(crate) seconds: f64,
}

impl Film {
    /// What the video says of itself.
    pub(crate) fn open(file: &File, stop: &dyn Fn(Duration) -> bool) -> Result<Self, Unread> {
        decoder().map_err(Unread::NoReader)?;
        let args = words(&[
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            FORMATS,
            // Not a cover or a thumbnail beside the sound.
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=codec_name,duration:format=duration",
            "-of",
            "flat",
            INPUT,
        ]);
        let said = run(FFPROBE, &args, file, ANSWER_BYTES, PROBE_TIME, stop);
        let said = said.map_err(changed_system)?;
        let said = String::from_utf8_lossy(&said);
        let field = |name: &str| {
            let line = said.lines().find_map(|line| line.strip_prefix(name))?;
            Some(line.strip_prefix('=')?.trim_matches('"'))
        };
        let Some(coding) = field("streams.stream.0.codec_name") else {
            return Err(Unread::Refused(NO_PICTURE.into()));
        };
        let lacking = LACKING.lock().unwrap_or_else(PoisonError::into_inner);
        if lacking.contains(coding) {
            return Err(Unread::NoReader(NO_DECODER.into()));
        }
        drop(lacking);
        // The picture can end before the sound does.
        let seconds = ["streams.stream.0.duration", "format.duration"]
            .into_iter()
            .filter_map(|name| field(name)?.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .reduce(f64::min);
        Ok(Self {
            coding: coding.to_owned(),
            seconds: seconds.unwrap_or(UNKNOWN_SECONDS),
            file: file
                .try_clone()
                .map_err(|e| Unread::NoReader(e.to_string()))?,
        })
    }

    /// Frame `n` (from 1) as an uncompressed picture file: upright, in the shape it is played
    /// in, at most `pixels` pixels in at most `most` bytes.
    pub(crate) fn picture(
        &self,
        n: u32,
        pixels: u64,
        most: u64,
        time: Duration,
        stop: &dyn Fn(Duration) -> bool,
    ) -> Result<Vec<u8>, Unread> {
        let pixels = pixels.min(most.saturating_sub(64) / 3).max(1);
        let most = usize::try_from(most).unwrap_or(usize::MAX);
        let time = time.clamp(LEAST_TIME, MOST_TIME);
        // `ffmpeg` turns a phone's video upright before this.
        let less = format!("min(1,sqrt({pixels}/(iw*sar*ih)))");
        let scale = format!(
            "scale=w='max(1,trunc(iw*sar*{less}))':h='max(1,trunc(ih*{less}))':flags=area,setsar=1,format=rgb24"
        );
        let at = format!("{:.3}", moment(self.seconds, n));
        // A picture that stands still can have its last frame long before the end, and then
        // the one before the moment is the one shown there.
        for exact in ["-accurate_seek", "-noaccurate_seek"] {
            let args = [
                &["-nostdin", "-filter_threads", "1"][..],
                &["-protocol_whitelist", "file", "-format_whitelist", FORMATS],
                &[exact, "-ss", &at, "-i", INPUT],
                &["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &scale],
                &PICTURE,
                &["pipe:1"],
            ]
            .concat();
            match run(FFMPEG, &words(&args), &self.file, most, time, stop) {
                Ok(picture) if picture.is_empty() => {}
                Err(Unread::NoReader(why)) => {
                    if why == NO_DECODER {
                        let mut lacking = LACKING.lock().unwrap_or_else(PoisonError::into_inner);
                        lacking.insert(self.coding.clone());
                    }
                    return Err(Unread::NoReader(why));
                }
                answer => return answer.map_err(changed_system),
            }
        }
        Err(Unread::Refused(REFUSED.into()))
    }
}

/// The programs end the same way for a bad file and for a system that changed under them.
fn changed_system(why: Unread) -> Unread {
    if !matches!(why, Unread::Refused(_)) {
        return why;
    }
    match ask() {
        Ok(()) => why,
        Err(lost) => {
            *DECODER.lock().unwrap_or_else(PoisonError::into_inner) = None;
            Unread::NoReader(lost)
        }
    }
}

pub(crate) fn run(
    program: &str,
    args: &[OsString],
    file: &File,
    most: usize,
    time: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<Vec<u8>, Unread> {
    let program = Path::new(program);
    let command = jsr_sys::sealed_over(program, args, file, MEMORY_BYTES, time.as_secs() + 1)
        .map_err(Unread::NoReader)?;
    let (out, said, status) =
        run_bounded(command, program, &[], most, time, stop).map_err(|why| {
            if why == "time-out" {
                Unread::Timeout
            } else {
                Unread::NoReader(why)
            }
        })?;
    let Some(status) = status else {
        return Err(Unread::Refused("too large".into()));
    };
    if status.success() {
        return Ok(out);
    }
    if let Some(why) = jsr_sys::never_started(&said) {
        return Err(Unread::NoReader(why));
    }
    let said = String::from_utf8_lossy(&said);
    if said.contains(LACKS) {
        return Err(Unread::NoReader(NO_DECODER.into()));
    }
    // bwrap answers 128 and more for a program a signal ended.
    if status.code().is_none_or(|code| code >= 128) {
        return Err(Unread::Died);
    }
    Err(Unread::Refused(REFUSED.into()))
}

#[cfg(test)]
mod names {
    use super::*;

    #[test]
    fn a_video_is_known_by_its_name_and_not_too_large() {
        for name in [
            "/a.b/VID_2024.MP4",
            "x.mov",
            "\u{fc}/Urlaub 1.m2ts",
            "a.b.webm",
        ] {
            assert!(is_film(name.as_bytes(), MAX_BYTES), "{name}");
        }
        for name in [
            "/a.mp4/notes",
            ".mp4",
            "main.ts",
            "talk.mp3",
            "a.mp4.txt",
            "mp4",
            "",
        ] {
            assert!(!is_film(name.as_bytes(), 5), "{name}");
        }
        assert!(!is_film(b"a.mp4", 0) && !is_film(b"a.mp4", MAX_BYTES + 1));
    }

    #[test]
    fn the_frames_stand_in_the_middle_of_four_equal_parts() {
        let at = |seconds| [1, 2, 3, 4].map(|n| moment(seconds, n));
        assert_eq!(at(8.0), [1.0, 3.0, 5.0, 7.0]);
        assert_eq!(at(80.0), [10.0, 30.0, 50.0, 70.0]);
    }
}

/// These need `ffmpeg` and `bwrap`, as looking at videos does, and end early without them. The
/// small films are made by `ffmpeg` itself.
#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use super::*;
    use std::{path::PathBuf, process::Command};

    struct Films(PathBuf);
    impl Films {
        fn new(name: &str) -> Option<Self> {
            let folder =
                std::env::temp_dir().join(format!("jsr-film-{name}-{}", std::process::id()));
            available().then(|| {
                std::fs::create_dir_all(&folder).unwrap();
                Self(folder)
            })
        }
        fn make(&self, name: &str, args: &str) -> File {
            let path = self.0.join(name);
            let made = Command::new(FFMPEG)
                .args(["-nostdin", "-y", "-v", "error"])
                .args(args.split(' '))
                .arg(&path)
                .current_dir(&self.0)
                .output()
                .unwrap();
            assert!(
                made.status.success(),
                "{}",
                String::from_utf8_lossy(&made.stderr)
            );
            File::open(path).unwrap()
        }
    }
    impl Drop for Films {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn frame(film: &File, n: u32, pixels: u64) -> Result<(u32, u32, Vec<u8>), Unread> {
        let never = |_| false;
        let film = Film::open(film, &never)?;
        let time = Duration::from_secs(20);
        let picture = film.picture(n, pixels, 1 << 24, time, &never)?;
        let mut lines = picture.splitn(4, |&b| b == b'\n');
        let mut line = || lines.next().unwrap().to_vec();
        assert_eq!(line(), b"P6");
        let size = String::from_utf8(line()).unwrap();
        let (w, h) = size.split_once(' ').unwrap();
        assert_eq!(line(), b"255");
        Ok((w.parse().unwrap(), h.parse().unwrap(), line()))
    }

    /// The four colours in turn, two seconds each, the upper left quarter white.
    const COLOURS: &str = "-filter_complex color=red:s=128x64:d=2[a];color=lime:s=128x64:d=2[b];color=blue:s=128x64:d=2[c];color=black:s=128x64:d=2[d];[a][b][c][d]concat=n=4,drawbox=w=64:h=32:c=white:t=fill";

    /// The strongest channel at a place given in eighths of the width and height, or none.
    fn colour((w, h, rgb): &(u32, u32, Vec<u8>), x: u32, y: u32) -> &'static str {
        let at = ((h * y / 8 * w + w * x / 8) * 3) as usize;
        match [rgb[at], rgb[at + 1], rgb[at + 2]].map(|v| v > 128) {
            [true, true, true] => "white",
            [true, false, false] => "red",
            [false, true, false] => "green",
            [false, false, true] => "blue",
            [false, false, false] => "black",
            _ => "another",
        }
    }

    #[test]
    fn four_frames_come_in_their_order_upright_and_small_enough() {
        let Some(films) = Films::new("order") else {
            return;
        };
        let film = films.make("a.mp4", &format!("{COLOURS} -c:v mpeg4 -q:v 2"));
        for (n, wanted) in [(1, "red"), (2, "green"), (3, "blue"), (4, "black")] {
            let got = frame(&film, n, 1_000_000).unwrap();
            assert_eq!((got.0, got.1), (128, 64));
            assert_eq!((colour(&got, 1, 1), colour(&got, 6, 6)), ("white", wanted));
        }
        for pixels in [1, 700, 5_000] {
            let (w, h, _) = frame(&film, 1, pixels).unwrap();
            assert!(u64::from(w * h) <= pixels, "{w} x {h}");
        }
        assert_eq!(frame(&film, 1, 5_000).unwrap().0, 100, "the shape stays");
        // A phone held upright: the same samples, and a note to turn them.
        films.make("turned.mp4", "-display_rotation 90 -i a.mp4 -c copy");
        let turned = File::open(films.0.join("turned.mp4")).unwrap();
        let got = frame(&turned, 2, 1_000_000).unwrap();
        assert_eq!((got.0, got.1), (64, 128));
        assert_eq!((colour(&got, 1, 6), colour(&got, 6, 1)), ("white", "green"));
        // Samples that are not square: it is played twice as wide.
        let wide = films.make("wide.avi", &format!("{COLOURS},setsar=2 -c:v mpeg4"));
        let got = frame(&wide, 3, 1_000_000).unwrap();
        assert_eq!((got.0, got.1), (256, 64));
    }

    #[test]
    fn a_video_without_length_or_with_one_still_picture_has_frames_too() {
        let Some(films) = Films::new("odd") else {
            return;
        };
        // As browsers record: written once, without going back to note the length.
        films.make("a.mp4", &format!("{COLOURS} -c:v mpeg4"));
        let live = films.make("live.mkv", "-i a.mp4 -c copy -live 1");
        assert_eq!(colour(&frame(&live, 2, 9_999).unwrap(), 6, 6), "green");
        // One picture for eight seconds.
        let still = films.make(
            "still.mkv",
            "-f lavfi -i color=red:s=64x64:r=1/8:d=8 -c:v mpeg4 -t 8",
        );
        for n in 1..=FRAMES {
            assert_eq!(
                colour(&frame(&still, n, 9_999).unwrap(), 4, 4),
                "red",
                "{n}"
            );
        }
    }

    #[test]
    fn what_is_no_video_is_refused_with_its_reason() {
        let Some(films) = Films::new("none") else {
            return;
        };
        let sound = films.make("sound.mp4", "-f lavfi -i sine=d=1 -c:a aac");
        assert_eq!(
            frame(&sound, 1, 9_999),
            Err(Unread::Refused(NO_PICTURE.into()))
        );
        films.make("a.avi", &format!("{COLOURS} -c:v mpeg4"));
        // Of a kind the program knows and is not let near.
        let other = films.make("b.gif", &format!("{COLOURS},scale=32:16"));
        let got = frame(&other, 1, 9_999);
        assert!(matches!(got, Err(Unread::Refused(_))), "{got:?}");
        let list = "ffconcat version 1.0\nfile 'a.avi'\n";
        let half = std::fs::read(films.0.join("a.avi")).unwrap();
        for (name, bytes) in [
            ("list.mp4", list.as_bytes()),
            ("text.mp4", b"not a video"),
            ("cut.avi", &half[..200]),
        ] {
            let path = films.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            let got = frame(&File::open(&path).unwrap(), 1, 9_999);
            assert!(matches!(got, Err(Unread::Refused(_))), "{name}: {got:?}");
        }
        assert!(available());
    }

    #[test]
    fn a_run_that_ends_does_not_wait() {
        let Some(films) = Films::new("stop") else {
            return;
        };
        let film = films.make("a.avi", &format!("{COLOURS} -c:v mpeg4"));
        let stopped = Film::open(&film, &|_| true).err();
        assert_eq!(stopped, Some(Unread::Timeout));
    }
}
