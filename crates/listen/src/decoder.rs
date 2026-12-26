//! Compressed sound (MP3, M4A, Ogg, Opus, FLAC, WMA): its samples come from a program the
//! person's system has, sealed off (`jsr_sys::sealed`). Nothing here decodes, ships or fetches a
//! decoder.
use crate::{MINUTE, RATE, plant, sound::collect};
use jsr_sys::Held;
use std::{
    ffi::OsString,
    io::Read,
    path::Path,
    process::Stdio,
    sync::Mutex,
    time::{Duration, Instant},
};

const PROGRAM: &str = "/usr/bin/ffmpeg";
/// As the photo programs': one of them stood still with less.
const MEMORY_BYTES: u64 = 4 << 30;
/// For one minute of sound, which took 0.1 to 0.3 s.
const TIME: Duration = Duration::from_secs(30);
const PROBE_TIME: Duration = Duration::from_secs(5);
const ERROR_BYTES: u64 = 65_536;
/// How long an answer that there is no decoder holds in a program that stays open.
const ASK_AGAIN: Duration = Duration::from_secs(60);
/// The containers it may open. Without this list a file could be a playlist of other files.
const FORMATS: &str = "aac,aiff,amr,asf,flac,mov,mp3,ogg,wav";
/// What the program says when it lacks the part for this coding, which another build may have.
const LACKS: &str = "no decoder found";

/// Why there are no samples.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Undecoded {
    /// Nothing on this system decodes it; the reason is for the details.
    NoDecoder(String),
    /// The program works and refused this file.
    Refused(String),
    Stopped,
}

static DECODER: Mutex<Option<(Instant, Result<(), String>)>> = Mutex::new(None);

fn decoder() -> Result<(), String> {
    let mut known = DECODER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((asked, answer)) = &*known
        && (answer.is_ok() || asked.elapsed() < ASK_AGAIN)
    {
        return answer.clone();
    }
    let answer = ask();
    *known = Some((Instant::now(), answer.clone()));
    answer
}

/// Whether the program works here at all, by a tenth of a second of sound.
fn ask() -> Result<(), String> {
    if let Some(why) = jsr_sys::sealing_lacks(&[PROGRAM]) {
        return Err(why);
    }
    let mut probe = b"RIFF\xa4\x0c\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x80\x0c\0\0".to_vec();
    probe.resize(probe.len() + 3_200, 1);
    let probe = Held::copy(&*probe, 1 << 20)?;
    match run(Path::new(PROGRAM), &probe, 0, PROBE_TIME, &|| false) {
        Ok(samples) if samples.len() == 1_600 => Ok(()),
        Err(Undecoded::NoDecoder(why)) => Err(why),
        _ => Err(format!("{PROGRAM} does not work")),
    }
}

/// Whether this system can decode compressed recordings now.
pub fn available() -> bool {
    decoder().is_ok()
}

/// Why it cannot.
pub fn lacks() -> Option<String> {
    decoder().err()
}

/// The samples of one minute (from 0) of the recording: none after its end.
pub(crate) fn minute(
    sound: &Held,
    minute: u32,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<i16>, Undecoded> {
    decoder().map_err(Undecoded::NoDecoder)?;
    let answer = run(Path::new(PROGRAM), sound, minute, TIME, stop);
    // It ends the same way for a bad file and for a system that changed under it.
    if matches!(answer, Err(Undecoded::Refused(_)))
        && let Err(why) = ask()
    {
        *DECODER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        return Err(Undecoded::NoDecoder(why));
    }
    answer
}

fn arguments(minute: u32) -> Vec<OsString> {
    let start = u64::from(minute) * 60;
    let from = start.to_string();
    // Behind the end of an Ogg file the program seeks to its last page and would play that.
    let (times, part) = if plant("listen-past-the-end") {
        ("-nostats", "anull".into())
    } else {
        ("-copyts", format!("atrim=start={start}:end={}", start + 60))
    };
    let rate = RATE.to_string();
    [
        "-nostdin",
        "-v",
        "error",
        "-threads",
        "1",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        FORMATS,
        times,
        "-ss",
        &from,
        "-i",
        "/proc/self/fd/0",
        "-map",
        "0:a:0",
        "-vn",
        "-sn",
        "-dn",
        "-af",
        &part,
        "-ac",
        "1",
        "-ar",
        &rate,
        "-threads",
        "1",
        "-f",
        "s16le",
        "pipe:1",
    ]
    .map(OsString::from)
    .into()
}

fn run(
    program: &Path,
    sound: &Held,
    minute: u32,
    time: Duration,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<i16>, Undecoded> {
    let mut command = jsr_sys::sealed_on(
        program,
        &arguments(minute),
        sound,
        MEMORY_BYTES,
        time.as_secs(),
    )
    .map_err(Undecoded::NoDecoder)?;
    let mut child = jsr_sys::no_window(&mut command)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Undecoded::NoDecoder(format!("{PROGRAM}: {e}")))?;
    let said = child.stderr.take();
    let said = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut said) = said {
            let _ = said.by_ref().take(ERROR_BYTES).read_to_end(&mut text);
            let _ = std::io::copy(&mut said, &mut std::io::sink());
        }
        text
    });
    let ended = collect(child, MINUTE * 2, time, stop)
        .map_err(|e| Undecoded::NoDecoder(format!("{PROGRAM}: {e}")))?;
    if ended.stopped {
        return Err(Undecoded::Stopped);
    }
    let Some(status) = ended.status else {
        return Err(Undecoded::Refused("decoding took too long".into()));
    };
    if status.success() {
        return Ok(samples(&ended.out));
    }
    let said = said.join().unwrap_or_default();
    if let Some(why) = jsr_sys::never_started(&said) {
        return Err(Undecoded::NoDecoder(why));
    }
    let said = String::from_utf8_lossy(&said);
    let last = said.lines().last().unwrap_or_default();
    if said.contains(LACKS) {
        return Err(Undecoded::NoDecoder(format!("{PROGRAM}: {last}")));
    }
    Err(Undecoded::Refused(
        "the decoder cannot read this file".into(),
    ))
}

pub(crate) fn samples(bytes: &[u8]) -> Vec<i16> {
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs.iter().map(|&pair| i16::from_le_bytes(pair)).collect()
}

#[cfg(test)]
#[cfg(target_os = "linux")]
mod tests {
    use super::*;
    use crate::wav::tests::wav;

    fn hold(bytes: &[u8]) -> Held {
        Held::copy(bytes, u64::MAX).unwrap()
    }

    /// Whatever this computer has, a file gives sound or one of the named reasons.
    #[test]
    fn a_recording_is_decoded_minute_by_minute_or_the_lack_of_a_decoder_is_named() {
        let get = |bytes: &[u8], n| minute(&hold(bytes), n, &|| false);
        let seconds = 61;
        let data = vec![3; RATE as usize * 2 * seconds];
        let file = wav(1, 1, RATE, 16, &data);
        assert!(arguments(2).contains(&"atrim=start=120:end=180".into()));
        // Three seconds of a tone. Its third minute is not its last page once more.
        let tone = include_bytes!("tone.opus");
        if !available() {
            assert!(matches!(get(&file, 0), Err(Undecoded::NoDecoder(why)) if !why.is_empty()));
            return;
        }
        assert_eq!(get(&file, 0).unwrap(), vec![0x303; MINUTE]);
        assert_eq!(get(&file, 1).unwrap(), vec![0x303; RATE as usize]);
        assert_eq!(get(&file, 2).unwrap(), []);
        assert!(get(tone, 0).unwrap().len().abs_diff(RATE as usize * 3) < 1_000);
        assert_eq!(get(tone, 2).unwrap(), []);
        for bad in [&b"not a sound"[..], b""] {
            assert!(matches!(get(bad, 0), Err(Undecoded::Refused(_))));
        }
        assert_eq!(
            minute(&hold(&file), 0, &|| true),
            Err(Undecoded::Stopped),
            "a run that ends does not wait"
        );
    }

    /// A start can fail for one recording and work for the next.
    #[test]
    fn a_start_that_fails_says_nothing_about_the_recording() {
        let gone = Path::new("/usr/bin/jsr-no-such-program");
        let got = run(gone, &hold(b"RIFF"), 0, TIME, &|| false);
        assert!(matches!(got, Err(Undecoded::NoDecoder(_))), "{got:?}");
    }

    /// A list of files is text that could name others, here one of the system's own.
    #[test]
    fn a_playlist_is_no_recording() {
        // The program could play the last one, so only the list of allowed kinds refuses it: a
        // plain sound of a kind recordings never have.
        let mut other = b".snd\0\0\0\x18\xff\xff\xff\xff\0\0\0\x03\0\0\x3e\x80\0\0\0\x01".to_vec();
        other.resize(other.len() + 32_000, 1);
        for list in [
            &b"ffconcat version 1.0\nfile 'usr/share/sounds/alsa/Front_Center.wav'\n"[..],
            b"#EXTM3U\n#EXTINF:1,\nfile:///usr/share/sounds/alsa/Front_Center.wav\n#EXT-X-ENDLIST\n",
            &other,
        ] {
            let got = minute(&hold(list), 0, &|| false);
            assert_eq!(matches!(got, Err(Undecoded::Refused(_))), available());
        }
    }
}
