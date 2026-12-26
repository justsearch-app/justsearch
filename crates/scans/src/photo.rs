//! iPhone photos (HEIC, HEIF): their pixels come from a picture program the person's system
//! has, sealed off (`jsr_sys::sealed`). Nothing here decodes, ships or fetches a decoder, and
//! the program's answer is only read in the guarded drawing helper, like any picture.
use crate::cheap::run_bounded;
use std::{
    ffi::OsString,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Why a photo has no page: the reason kept with its drawing, and what the window looks for.
pub const NO_READER: &str = "this computer has no program that can read HEIC photos";
const REFUSED: &str = "the system's picture program cannot read this HEIC photo";
/// A small HEVC photo, red beside blue. Many systems have the program and lack the decoder.
const PROBE: &[u8] = include_bytes!("photo-probe.heic");
const PROBE_TIME: Duration = Duration::from_secs(5);
/// As the page reader's (`cheap::MEMORY_BYTES`). With 2 GiB one of the programs stood still.
const MEMORY_BYTES: u64 = 4 << 30;
/// How long an answer that there is no reader holds in a program that stays open.
const ASK_AGAIN: Duration = Duration::from_secs(60);
/// The drawing makers of these photos: with a reader, and on a system without one. The second
/// settles a photo's page, so that it is not tried in vain, until a reader appears.
const READ: &str = "pictures heif-1";
const UNREAD: &str = "pictures heif-0";

/// The programs asked, the first that works.
#[derive(Clone, Copy, Debug)]
enum Program {
    /// ImageMagick 7: the quicker one, with uncompressed output.
    Magick,
    /// libheif's thumbnailer, part of Ubuntu's ordinary desktop.
    Thumbnailer,
}
impl Program {
    fn path(self) -> &'static Path {
        Path::new(match self {
            Self::Magick => "/usr/bin/magick",
            Self::Thumbnailer => "/usr/bin/heif-thumbnailer",
        })
    }
    /// The whole main picture, upright, with at most this many pixels.
    fn args(self, gray: bool, pixels: u64) -> Vec<OsString> {
        let words = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
        match self {
            Self::Magick => {
                // It rounds both sides after fitting, which can go past the number asked for.
                let below = pixels - pixels / 100 - (2 * pixels.isqrt()).min(pixels / 2);
                let fit = format!("{below}@>");
                let mut args = words(&["-limit", "disk", "0", "heic:-[0]", "-scale", &fit]);
                if gray {
                    args.extend(words(&["-grayscale", "Rec601Luma"]));
                }
                let to = if gray { "pgm:-" } else { "ppm:-" };
                args.extend(words(&["-depth", "8", to]));
                args
            }
            Self::Thumbnailer => {
                let side = pixels.isqrt().to_string();
                words(&["-p", "-s", &side, "/proc/self/fd/0", "/dev/stdout"])
            }
        }
    }
}

/// Why this photo gave no pixels.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unread {
    /// Nothing on this system reads such photos; the reason is for the technical details.
    NoReader(String),
    /// The reader works and refused this file.
    Refused(String),
    Died,
    Timeout,
}

static READER: Mutex<Option<(Instant, Result<Program, String>)>> = Mutex::new(None);

fn reader() -> Result<Program, String> {
    let mut known = READER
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
fn ask() -> Result<Program, String> {
    let mut why = Vec::new();
    for program in [Program::Magick, Program::Thumbnailer] {
        let name = program.path().display();
        if !program.path().is_file() {
            why.push(format!("no {name}"));
            continue;
        }
        match run(program, PROBE, false, 4096, 1 << 20, PROBE_TIME, &|_| false) {
            Ok(_) => return Ok(program),
            Err(e) => why.push(format!("{name}: {e:?}")),
        }
    }
    Err(why.join("; "))
}
/// Whether this system can read HEIC photos now.
pub fn available() -> bool {
    reader().is_ok()
}

/// Whether this is a HEIC photo while nothing on this system reads one. The file is left at
/// its beginning.
pub fn no_reader_for(file: &mut std::fs::File) -> std::io::Result<bool> {
    Ok(!available() && begins_as_photo(file)?)
}
fn begins_as_photo(file: &mut std::fs::File) -> std::io::Result<bool> {
    use std::io::{Read, Seek};
    let mut first = Vec::new();
    file.by_ref().take(4096).read_to_end(&mut first)?;
    file.rewind()?;
    Ok(jsr_pictures::is_heif(&first))
}

/// The photo as an ordinary picture file, grey for the page reader: at most `pixels` pixels
/// in at most `most` bytes.
pub(crate) fn read(
    photo: &[u8],
    gray: bool,
    pixels: u64,
    most: u64,
    deadline: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<Vec<u8>, Unread> {
    let program = reader().map_err(Unread::NoReader)?;
    let channels = if gray { 1 } else { 3 };
    let pixels = pixels.min(most.saturating_sub(64) / channels);
    let answer = run(program, photo, gray, pixels, most, deadline, stop);
    // Both programs end the same way for a bad file and for a system that changed under them.
    if matches!(answer, Err(Unread::Refused(_)))
        && let Err(why) = run(program, PROBE, false, 4096, 1 << 20, PROBE_TIME, &|_| false)
    {
        *READER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        return Err(Unread::NoReader(format!("{why:?}")));
    }
    answer
}
fn run(
    program: Program,
    photo: &[u8],
    gray: bool,
    pixels: u64,
    most: u64,
    deadline: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<Vec<u8>, Unread> {
    let args = program.args(gray, pixels);
    run_as(program.path(), &args, photo, most, deadline, stop)
}
fn run_as(
    program: &Path,
    args: &[OsString],
    photo: &[u8],
    most: u64,
    deadline: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<Vec<u8>, Unread> {
    // Several threads decode one photo, so processor time runs ahead of the clock.
    let cpu = deadline.as_secs() * 4 + 1;
    let command =
        jsr_sys::sealed(program, args, photo, MEMORY_BYTES, cpu).map_err(Unread::NoReader)?;
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    match run_bounded(command, program, &[], most, deadline, stop) {
        Err(why) if why == "time-out" => Err(Unread::Timeout),
        Err(why) => Err(Unread::NoReader(why)),
        Ok((_, _, None)) => Err(Unread::Refused("too large".into())),
        Ok((out, _, Some(status))) if status.success() && !out.is_empty() => Ok(out),
        Ok((_, said, Some(_)))
            if let Some(why) = jsr_sys::never_started(&said)
                && !crate::plant("photo-refused-by-a-failed-start") =>
        {
            Err(Unread::NoReader(why))
        }
        // bwrap answers 128 and more for a program a signal ended.
        Ok((_, _, Some(status))) if status.code().is_none_or(|code| code >= 128) => {
            Err(Unread::Died)
        }
        Ok(_) => Err(Unread::Refused(REFUSED.into())),
    }
}

/// Whether a picture reading says that its file is such a photo.
pub(crate) fn is(reader: &jsr_record::Record<'_>) -> bool {
    reader
        .parts
        .iter()
        .any(|p| p.name == "field-picture-format" && p.bytes == b"heif")
}
/// The drawing maker for such a photo. One read earlier keeps its reading without a reader.
pub(crate) fn drawing(read_before: bool) -> &'static str {
    if read_before || available() {
        READ
    } else {
        UNREAD
    }
}
pub(crate) fn unread(drawing: &str) -> bool {
    drawing == UNREAD
}
/// Whether a page was settled for want of a reader, by its place's reasons.
pub fn unsupported<'a>(mut reasons: impl Iterator<Item = &'a String>) -> bool {
    reasons.any(|reason| reason.strip_prefix("drawing failed ") == Some(NO_READER))
}

/// The notes of a page drawn this way. Another version of the program can give slightly other
/// pixels, so the page is known by its file and not by them (`decide::pixel_hash`).
pub(crate) fn notes(fingerprint: &[u8; 32]) -> String {
    format!("{NOTE}{}", jsr_record::lower_hex(fingerprint))
}
pub(crate) const NOTE: &str = "system-read photo ";

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_photo_is_known_by_its_beginning_and_left_there() {
        use std::io::Read;
        let path = std::env::temp_dir().join(format!("jsr-photo-begins-{}", std::process::id()));
        for (bytes, photo) in [(PROBE, true), (b"\x89PNG", false), (b"", false)] {
            std::fs::write(&path, bytes).unwrap();
            let mut file = std::fs::File::open(&path).unwrap();
            assert_eq!(begins_as_photo(&mut file).unwrap(), photo);
            let mut whole = Vec::new();
            file.read_to_end(&mut whole).unwrap();
            assert_eq!(whole, bytes);
        }
        std::fs::remove_file(path).unwrap();
    }

    /// A start can fail for one photo and work for the next, when memory is short for example.
    #[test]
    fn a_start_that_fails_says_nothing_about_the_photo() {
        let time = Duration::from_secs(20);
        let gone = Path::new("/usr/bin/jsr-no-such-program");
        let got = run_as(gone, &[], PROBE, 1 << 20, time, &|_| false);
        assert!(matches!(got, Err(Unread::NoReader(_))), "{got:?}");
    }

    /// Whatever this computer has, a photo gives a picture or one of the named reasons.
    #[test]
    fn a_photo_is_read_whole_or_its_lack_of_a_reader_is_named() {
        let read = |photo: &[u8]| {
            let time = Duration::from_secs(20);
            read(photo, true, 1000, 1 << 20, time, &|_| false)
        };
        if !available() {
            assert!(matches!(read(PROBE), Err(Unread::NoReader(why)) if !why.is_empty()));
            return;
        }
        let page = jsr_pictures::page(&read(PROBE).unwrap(), 1, Default::default()).unwrap();
        // 64 by 64, made to fit 1,000 pixels, red (grey about 88) beside blue (about 67).
        assert!((25..=32).contains(&page.width) && page.width == page.height);
        let row = &page.gray[..page.width as usize];
        assert!(row[2].abs_diff(88) < 9 && row[row.len() - 3].abs_diff(67) < 9);
        assert!(matches!(read(&PROBE[..300]), Err(Unread::Refused(_))));
        // Never above the ceiling, which the helper would refuse.
        for pixels in [500, 700, 1000, 1500, 2100, 3000] {
            let time = Duration::from_secs(20);
            let photo = super::read(PROBE, false, pixels, 1 << 20, time, &|_| false).unwrap();
            let size = jsr_pictures::page(&photo, 1, jsr_pictures::Settings { max_pixels: pixels });
            assert!(size.is_ok(), "{pixels}: {:?}", size.err());
        }
        assert!(matches!(read(b"not a photo"), Err(Unread::Refused(_))));
    }
}
