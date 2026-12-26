//! One recording as minutes of samples: WAV by the program's own reader in the bounded helper,
//! everything else, and WAV files with another coding, by a decoder of the system.
use crate::{
    MINUTE,
    decoder::{self, Undecoded},
};
use jsr_sys::{Held, ReaderChild};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Seek},
    process::ExitStatus,
    time::{Duration, Instant},
};

/// The largest file handed to a decoder, which gets it in memory. A guess: some 9 hours at 128
/// kbit a second. WAV files are read from the disk and have no bound of their own.
pub const MAX_DECODED_BYTES: u64 = 512 << 20;
/// For one minute out of a WAV file.
const TIME: Duration = Duration::from_secs(30);

/// Names of recordings. The sound of films is left out for now (README).
/// The endings of recordings.
pub const NAMES: [&str; 13] = [
    "aac", "aif", "aiff", "amr", "flac", "m4a", "m4b", "mp3", "oga", "ogg", "opus", "wav", "wma",
];

/// Whether a file with this name and size is a recording that can be heard.
pub fn is_sound(name: &[u8], size: u64) -> bool {
    let name = name.rsplit(|&b| b == b'/').next().unwrap_or(name);
    let Some(dot) = name.iter().rposition(|&b| b == b'.').filter(|&at| at > 0) else {
        return false;
    };
    let ending = String::from_utf8_lossy(&name[dot + 1..]).to_ascii_lowercase();
    NAMES.contains(&&*ending) && size > 0 && (ending == "wav" || size <= MAX_DECODED_BYTES)
}

/// What is there of one minute.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    /// 16,000 a second, none where the recording is over.
    Samples(Vec<i16>),
    /// The file cannot be read, and that will not change; the reason in words.
    Broken(String),
    /// Not now: no program here decodes it, or its bytes could not be read.
    Wait(String),
    /// The caller asked to stop.
    Stopped,
}

/// A recording under way.
pub struct Sound {
    file: File,
    helper: Vec<OsString>,
    /// None while it is read as WAV.
    held: Option<Held>,
}

impl Sound {
    /// `helper` starts the program's own bounded reader; `sound` and the minute follow it.
    pub fn open(file: File, helper: &[OsString]) -> Result<Self, Piece> {
        let mut sound = Self {
            file,
            helper: helper.into(),
            held: None,
        };
        let mut head = Vec::new();
        // Its reader so far, a fingerprint, left it at its end.
        let read = sound
            .file
            .rewind()
            .and_then(|()| (&sound.file).take(12).read_to_end(&mut head));
        read.map_err(|e| Piece::Wait(e.to_string()))?;
        if !(head.starts_with(b"RIFF") && head.ends_with(b"WAVE")) {
            sound.hold()?;
        }
        Ok(sound)
    }

    fn hold(&mut self) -> Result<(), Piece> {
        if let Some(why) = decoder::lacks() {
            return Err(Piece::Wait(format!(
                "this computer has no program that decodes this recording: {why}"
            )));
        }
        let wait = |e: io::Error| Piece::Wait(e.to_string());
        self.file.rewind().map_err(wait)?;
        if self.file.metadata().map_err(wait)?.len() > MAX_DECODED_BYTES {
            return Err(Piece::Broken("too large for a decoder".into()));
        }
        let held = Held::copy(&self.file, MAX_DECODED_BYTES).map_err(Piece::Wait)?;
        self.held = Some(held);
        Ok(())
    }

    /// One minute, from 0.
    pub fn minute(&mut self, minute: u32, stop: &dyn Fn() -> bool) -> Piece {
        if self.held.is_none() {
            match self.plain(minute, stop) {
                Ok(Some(piece)) => return piece,
                Ok(None) => {}
                Err(error) => return Piece::Wait(error.to_string()),
            }
            if let Err(piece) = self.hold() {
                return piece;
            }
        }
        let Some(held) = &self.held else {
            return Piece::Wait("the recording is not held".into());
        };
        match decoder::minute(held, minute, stop) {
            Ok(samples) => Piece::Samples(samples),
            Err(Undecoded::NoDecoder(why)) => Piece::Wait(why),
            Err(Undecoded::Refused(why)) => Piece::Broken(why),
            Err(Undecoded::Stopped) => Piece::Stopped,
        }
    }

    /// A minute from the bounded helper; None when the file needs a decoder.
    fn plain(&mut self, minute: u32, stop: &dyn Fn() -> bool) -> io::Result<Option<Piece>> {
        let (program, args) = self
            .helper
            .split_first()
            .ok_or_else(|| io::Error::other("no helper command"))?;
        self.file.rewind()?;
        let mut command = jsr_sys::document_helper_command(program, args);
        command
            .arg("sound")
            .arg(format!("minute={minute}"))
            .arg(format!("ms={}", TIME.as_millis()));
        let child = jsr_sys::spawn_reader(&mut command, Some(self.file.try_clone()?))?;
        let ended = collect(child, MINUTE * 2 + 1, TIME, stop)?;
        if ended.stopped {
            return Ok(Some(Piece::Stopped));
        }
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        Ok(Some(match (ended.status, ended.out.split_first()) {
            // Also from a helper that could not take away its own rights.
            (Some(_), Some((&WAIT, rest))) => Piece::Wait(text(rest)),
            (Some(status), Some((kind, rest))) if status.success() => match *kind {
                SAMPLES => Piece::Samples(decoder::samples(rest)),
                BROKEN => Piece::Broken(text(rest)),
                _ => return Ok(None),
            },
            _ => Piece::Broken("reading it failed".into()),
        }))
    }
}

/// The first byte of the helper's answer.
const SAMPLES: u8 = b'S';
const BROKEN: u8 = b'B';
const WAIT: u8 = b'W';
const OTHER: u8 = b'O';

/// The helper's side: one minute of a WAV file, or why not.
pub fn answer(file: &mut (impl Read + Seek), minute: u32) -> Vec<u8> {
    use crate::wav::Unread;
    match crate::wav::minute(file, minute) {
        Ok(samples) => std::iter::once(SAMPLES)
            .chain(samples.iter().flat_map(|v| v.to_le_bytes()))
            .collect(),
        Err(Unread::Other) => said(OTHER, ""),
        Err(Unread::Broken(why)) => said(BROKEN, why),
        Err(Unread::Io(why)) => said(WAIT, &why),
    }
}

fn said(kind: u8, text: &str) -> Vec<u8> {
    [&[kind], text.as_bytes()].concat()
}

/// The answer of a helper that must not read the recording now.
pub fn unread(why: &str) -> Vec<u8> {
    said(WAIT, why)
}

pub(crate) struct Ended {
    /// None when its time was up or it was stopped.
    pub status: Option<ExitStatus>,
    pub stopped: bool,
    pub out: Vec<u8>,
}

/// What a child writes, at most `most` bytes, within its time and until `stop`.
pub(crate) fn collect(
    child: impl Into<ReaderChild>,
    most: usize,
    time: Duration,
    stop: &dyn Fn() -> bool,
) -> io::Result<Ended> {
    let mut child: ReaderChild = child.into();
    let end = Instant::now() + time;
    let (send, receive) = std::sync::mpsc::channel();
    // Not waited for after the end: a child of the program can keep the pipe open.
    if let Some(mut out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.by_ref().take(most as u64).read_to_end(&mut bytes);
            let _ = io::copy(&mut out, &mut io::sink());
            let _ = send.send(bytes);
        });
    }
    let mut out = None;
    let mut stopped = false;
    let status = loop {
        if out.is_none() {
            match receive.recv_timeout(Duration::from_millis(20)) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                got => out = Some(got.unwrap_or_default()),
            }
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
        if out.is_some()
            && let Some(status) = child.try_wait()?
        {
            break Some(status);
        }
        stopped = stop();
        if stopped || Instant::now() >= end {
            let _ = child.kill();
            child.wait()?;
            break None;
        }
    };
    Ok(Ended {
        status,
        stopped,
        out: out.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RATE, wav::tests::wav};

    #[test]
    fn a_recording_is_known_by_its_name() {
        for name in [
            "/a.b/Talk.MP3",
            "voice.opus",
            "x.wav",
            "ü/Besprechung 1.m4a",
        ] {
            assert!(is_sound(name.as_bytes(), 5), "{name}");
        }
        for name in ["/a.mp3/notes", ".mp3", "film.mp4", "mp3", "a.mp3.txt", ""] {
            assert!(!is_sound(name.as_bytes(), 5), "{name}");
        }
        assert!(!is_sound(b"a.mp3", 0));
        assert!(!is_sound(b"a.mp3", MAX_DECODED_BYTES + 1));
        assert!(is_sound(b"a.wav", MAX_DECODED_BYTES + 1));
    }

    /// The helper's answer through a program that gives it as its own output.
    #[cfg(unix)]
    #[test]
    fn the_helpers_answer_becomes_a_piece() {
        let dir = std::env::temp_dir().join(format!("jsr-sound-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.wav");
        std::fs::write(&path, wav(1, 1, RATE, 16, &[7; 64])).unwrap();
        let ask = |script: &str| {
            let helper = ["/usr/bin/env", "sh", "-c", script, "sh"].map(OsString::from);
            let mut file = File::open(&path).unwrap();
            file.seek(io::SeekFrom::End(0)).unwrap();
            let mut sound = Sound::open(file, &helper).ok().unwrap();
            sound.minute(3, &|| false)
        };
        assert_eq!(ask("printf 'S\\1\\0\\2\\0'"), Piece::Samples(vec![1, 2]));
        assert_eq!(ask("printf S"), Piece::Samples(vec![]));
        assert_eq!(ask("printf Bbad"), Piece::Broken("bad".into()));
        assert_eq!(ask("printf Wlater; exit 3"), Piece::Wait("later".into()));
        assert_eq!(
            ask("printf \"B$1 $2 $3\""),
            Piece::Broken("sound minute=3 ms=30000".into())
        );
        assert!(matches!(ask("printf S; exit 3"), Piece::Broken(_)));
        assert!(matches!(ask(""), Piece::Broken(_)));
        // Another coding goes to the system's decoder, which here can read it.
        let other = ask("printf O");
        if decoder::available() {
            assert_eq!(other, Piece::Samples(vec![]), "no fourth minute");
        } else {
            assert!(matches!(other, Piece::Wait(_)));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_helper_answers_with_samples_or_a_reason() {
        let ask = |file: &[u8], minute| answer(&mut io::Cursor::new(file), minute);
        let good = wav(1, 1, RATE, 16, &[7, 0, 9, 0]);
        assert_eq!(ask(&good, 0), [SAMPLES, 7, 0, 9, 0]);
        assert_eq!(ask(&good, 1), [SAMPLES]);
        assert_eq!(ask(b"RIFF", 0), b"Bthe file ends early");
        assert_eq!(ask(&wav(2, 1, RATE, 16, &[]), 0), [OTHER]);
    }
}
