//! One recording as minutes of samples, read in the program's own bounded helper. What nothing
//! there can decode goes to a decoder of the system, where there is one.
use crate::{
    MINUTE,
    decoder::{self, Undecoded},
    plant,
};
use jsr_sys::{Held, ReaderChild};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Seek},
    process::ExitStatus,
    time::{Duration, Instant},
};

/// The largest file heard, for the system's decoder gets it in memory. A guess: some 9 hours at
/// 128 kbit a second. WAV files are read from the disk and have no bound of their own.
pub const MAX_DECODED_BYTES: u64 = 512 << 20;
/// For one minute out of a file.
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

/// Whether only a decoder of the system can hear a file with this name, and there is none.
pub fn is_beyond(name: &[u8]) -> bool {
    let name = name.to_ascii_lowercase();
    (name.ends_with(b".wma") || name.ends_with(b".amr")) && !decoder::available()
}

/// What is there of one minute.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    /// 16,000 a second, none where the recording is over.
    Samples(Vec<i16>),
    /// The file cannot be read, and that will not change; the reason in words.
    Broken(String),
    /// Not now: its bytes could not be read.
    Wait(String),
    /// Nothing on this computer decodes it; the reason in words.
    Unknown(String),
    /// The caller asked to stop.
    Stopped,
}

/// A recording under way.
pub struct Sound {
    file: File,
    helper: Vec<OsString>,
    system: System,
}

/// The system's decoder and this recording.
enum System {
    NotAsked,
    Reads(Held),
    /// It gives nothing for it where the helper gives something.
    Refused,
}

/// What the bounded helper made of a minute.
#[derive(Debug, PartialEq, Eq)]
enum Own {
    Done(Piece),
    /// The system's decoder may do better. Without one this stands.
    Rather(Piece),
}

impl Sound {
    /// `helper` starts the program's own bounded reader; `sound` and the minute follow it.
    pub fn open(file: File, helper: &[OsString]) -> Self {
        Self {
            file,
            helper: helper.into(),
            system: System::NotAsked,
        }
    }

    /// The file for the system's decoder, if there is one and the file is not too large for it.
    fn hold(&self) -> Result<Option<Held>, Piece> {
        let wait = |e: io::Error| Piece::Wait(e.to_string());
        if !decoder::available() || plant("listen-no-second-decoder") {
            return Ok(None);
        }
        if self.file.metadata().map_err(wait)?.len() > MAX_DECODED_BYTES {
            return Ok(None);
        }
        // Its reader so far, a fingerprint or the helper, left it somewhere.
        (&self.file).rewind().map_err(wait)?;
        let held = Held::copy(&self.file, MAX_DECODED_BYTES);
        held.map(Some).map_err(Piece::Wait)
    }

    /// One minute, from 0.
    pub fn minute(&mut self, minute: u32, stop: &dyn Fn() -> bool) -> Piece {
        if let System::Reads(held) = &self.system {
            return system(held, minute, stop);
        }
        let own = match self.own(minute, stop) {
            Ok(Own::Rather(own)) if matches!(self.system, System::NotAsked) => own,
            Ok(Own::Done(piece) | Own::Rather(piece)) => return piece,
            Err(error) => return Piece::Wait(error.to_string()),
        };
        let held = match self.hold() {
            Ok(Some(held)) => held,
            Ok(None) => return own,
            Err(piece) => return piece,
        };
        let piece = system(&held, minute, stop);
        if matches!(
            (&piece, &own),
            (Piece::Broken(_) | Piece::Unknown(_), Piece::Samples(_))
        ) && !plant("listen-refusal-counts-more")
        {
            self.system = System::Refused;
            return own;
        }
        self.system = System::Reads(held);
        piece
    }

    /// A minute from the bounded helper.
    fn own(&self, minute: u32, stop: &dyn Fn() -> bool) -> io::Result<Own> {
        for _ in 0..2 {
            // A crash or too long a time can come from the state of the computer: once more.
            if let Some(own) = self.ask(minute, stop)? {
                return Ok(own);
            }
            if plant("listen-blames-at-once") {
                break;
            }
        }
        Ok(Own::Rather(Piece::Broken("reading it failed".into())))
    }

    /// None: the helper crashed, or its time was up.
    fn ask(&self, minute: u32, stop: &dyn Fn() -> bool) -> io::Result<Option<Own>> {
        let (program, args) = self
            .helper
            .split_first()
            .ok_or_else(|| io::Error::other("no helper command"))?;
        (&self.file).rewind()?;
        let mut command = jsr_sys::document_helper_command(program, args);
        command
            .arg("sound")
            .arg(format!("minute={minute}"))
            .arg(format!("ms={}", TIME.as_millis()));
        let child = jsr_sys::spawn_reader(&mut command, Some(self.file.try_clone()?))?;
        let ended = collect(child, MINUTE * 2 + 1, TIME, stop)?;
        if ended.stopped {
            return Ok(Some(Own::Done(Piece::Stopped)));
        }
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        Ok(Some(match (ended.status, ended.out.split_first()) {
            // Also from a helper that could not take away its own rights.
            (Some(_), Some((&WAIT, rest))) => Own::Done(Piece::Wait(text(rest))),
            (Some(status), Some((kind, rest))) if status.success() => match *kind {
                SAMPLES => Own::Done(Piece::Samples(decoder::samples(rest))),
                PART => Own::Rather(Piece::Samples(decoder::samples(rest))),
                BROKEN => Own::Done(Piece::Broken(text(rest))),
                DAMAGED => Own::Rather(Piece::Broken(text(rest))),
                OTHER => Own::Rather(Piece::Unknown(NOTHING.into())),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        }))
    }
}

/// A minute from the system's decoder.
fn system(held: &Held, minute: u32, stop: &dyn Fn() -> bool) -> Piece {
    match decoder::minute(held, minute, stop) {
        Ok(samples) => Piece::Samples(samples),
        Err(Undecoded::NoDecoder(why)) => Piece::Unknown(why),
        Err(Undecoded::Refused(why)) => Piece::Broken(why),
        Err(Undecoded::Stopped) => Piece::Stopped,
    }
}

/// Why a recording of another coding is not heard.
const NOTHING: &str = "this computer has no program that decodes this recording";

/// The first byte of the helper's answer.
const SAMPLES: u8 = b'S';
/// Samples too, of which another decoder may give more.
const PART: u8 = b'P';
const BROKEN: u8 = b'B';
/// Broken for the decoders here; another may still read it.
const DAMAGED: u8 = b'D';
const WAIT: u8 = b'W';
const OTHER: u8 = b'O';

/// The helper's side: one minute of a recording, or why not.
pub fn answer(file: &mut (impl Read + Seek + Send + Sync), minute: u32) -> Vec<u8> {
    use crate::{packed::Packed, wav::Unread};
    let given = |kind: u8, samples: Vec<i16>| {
        std::iter::once(kind)
            .chain(samples.iter().flat_map(|v| v.to_le_bytes()))
            .collect()
    };
    match crate::wav::minute(file, minute) {
        Ok(samples) => return given(SAMPLES, samples),
        Err(Unread::Other) => {}
        Err(Unread::Broken(why)) => return said(BROKEN, why),
        Err(Unread::Io(why)) => return said(WAIT, &why),
    }
    match crate::packed::minute(file, minute) {
        Packed::Samples { samples, whole } => given(
            if whole || plant("listen-part-called-whole") {
                SAMPLES
            } else {
                PART
            },
            samples,
        ),
        Packed::Other => said(OTHER, ""),
        Packed::Damaged(why) => said(DAMAGED, why),
        Packed::Io(why) => said(WAIT, &why),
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
            let mut sound = Sound::open(file, &helper);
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
        // What the helper cannot read, or not all of, goes to the system's decoder, which can.
        // Without one the helper's word stands.
        let failed = || Piece::Broken("reading it failed".into());
        for (script, alone) in [
            ("printf O", Piece::Unknown(NOTHING.into())),
            ("printf Dbad", Piece::Broken("bad".into())),
            ("printf 'P\\1\\0'", Piece::Samples(vec![1])),
            ("printf S; exit 3", failed()),
            ("", failed()),
        ] {
            let there = decoder::available();
            let want = if there { Piece::Samples(vec![]) } else { alone };
            assert_eq!(ask(script), want, "{script}: no fourth minute");
        }
        // Once is no crash: a lack of memory passes.
        let once = "test -e once || { touch once; exit 3; }; printf 'S\\1\\0'";
        let once = once.replace("once", &dir.join("once").display().to_string());
        assert_eq!(ask(&once), Piece::Samples(vec![1]));
        // Nor can that one read this file: what the helper has of it stays, also the next time.
        std::fs::write(&path, "not a sound").unwrap();
        assert_eq!(ask("printf 'P\\1\\0'"), Piece::Samples(vec![1]));
        assert!(matches!(ask("printf Dbad"), Piece::Broken(_)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_helper_answers_with_samples_or_a_reason() {
        let ask = |file: &[u8], minute| answer(&mut io::Cursor::new(file), minute);
        let good = wav(1, 1, RATE, 16, &[7, 0, 9, 0]);
        assert_eq!(ask(&good, 0), [SAMPLES, 7, 0, 9, 0]);
        assert_eq!(ask(&good, 1), [SAMPLES]);
        assert_eq!(ask(b"RIFF", 0), b"Bthe file ends early");
        assert_eq!(ask(include_bytes!("sounds/old.wma"), 0), [OTHER]);
        assert_eq!(ask(b"this is not a sound", 0)[0], DAMAGED);
        let packed = ask(include_bytes!("sounds/flac.flac"), 1);
        assert_eq!((packed[0], packed.len()), (SAMPLES, 1 + 4 * RATE as usize));
        assert_eq!(ask(include_bytes!("sounds/aac.aac"), 0)[0], PART);
    }
}
