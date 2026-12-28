//! Videos: a few of their frames come from the system's own programs, sealed off: on Linux from
//! `ffmpeg`, where the person has it (`sealed`), on Windows from its media parts (`parts`). Nothing
//! here ships or fetches a decoder, and a frame is only read in the guarded drawing helper, like
//! any picture. Their sound is left alone.

#[cfg(windows)]
mod parts;
#[cfg(not(windows))]
mod sealed;
#[cfg(windows)]
use parts as system;
#[cfg(not(windows))]
use sealed as system;
#[cfg(not(windows))]
pub(crate) use sealed::{FFMPEG, FFPROBE, PICTURE, run, words};

pub(crate) use system::Film;
pub use system::lacks;

/// The kind of a video's drawing, and of its place in an index once it was looked at.
pub const KIND: &str = "video";
/// Frames taken of every video first, whatever its length. They are the first pages of its drawing.
pub const FRAMES: u32 = 4;
/// And of a long one at most, so that no more than about half a minute lies between two in up to
/// an hour.
pub const MOST_FRAMES: u32 = 108;
/// The largest video opened. Only its identity needs all of its bytes, once.
pub const MAX_BYTES: u64 = 4 << 30;
/// Why a video without anything to see has no frame.
pub const NO_PICTURE: &str = "this video has no picture";
/// Why a video waits for another run: its file did not answer in time, which a drive that wakes up
/// or is far away does too.
pub const SLOW: &str = "this video could not be opened in time";
/// Why a frame is missing on this system and may come on another.
pub const NO_DECODER: &str = "this computer has no program that decodes this video";

/// Names of videos. `ts` is left out: far more files of that name are program text.
/// The endings of videos.
pub const NAMES: [&str; 13] = [
    "3gp", "avi", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "ogv", "webm", "wmv",
];
/// Some recordings made in a browser do not say how long they are. This is a guess.
pub const UNKNOWN_SECONDS: f64 = 8.0;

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
    seconds * share(n)
}

/// How many frames a video this long gets in all.
pub fn frames(seconds: f64) -> u32 {
    match seconds {
        s if s >= 1200.0 => MOST_FRAMES,
        s if s >= 300.0 => 9 * FRAMES,
        s if s >= 150.0 => 3 * FRAMES,
        _ => FRAMES,
    }
}

/// How much of the video lies before that. Three times as many equal shares have the middles of the
/// ones before among theirs, so a frame keeps its place however many follow it.
pub fn share(n: u32) -> f64 {
    let (mut before, mut all) = (0, FRAMES);
    while n > all {
        (before, all) = (all, 3 * all);
    }
    let k = n.max(1) - before - 1;
    let odd = if before == 0 {
        2 * k + 1
    } else {
        // Every odd number that is no multiple of three.
        6 * (k / 2) + if k.is_multiple_of(2) { 1 } else { 5 }
    };
    f64::from(odd) / f64::from(2 * all)
}

#[cfg(test)]
mod names {
    use super::*;

    #[test]
    fn a_long_video_gets_more_frames_evenly_and_the_first_four_stay() {
        assert_eq!([1, 2, 3, 4].map(share), [0.125, 0.375, 0.625, 0.875]);
        for (seconds, all) in [
            (20.0, 4),
            (150.0, 12),
            (299.0, 12),
            (300.0, 36),
            (7200.0, 108),
        ] {
            assert_eq!(frames(seconds), all, "{seconds}");
            let mut at: Vec<f64> = (1..=all).map(share).collect();
            at.sort_by(f64::total_cmp);
            for (i, share) in at.iter().enumerate() {
                let middle = (i as f64 + 0.5) / f64::from(all);
                assert!((share - middle).abs() < 1e-9, "{i} of {all}: {share}");
            }
        }
    }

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
