//! A video or recording as it is played: plain pictures and plain sound from any second on, one
//! part after the other. The system's `ffmpeg` reads the file, sealed off (`jsr_sys::sealed_over`),
//! and hands out bare samples. A second one, sealed off as well, which never sees the file, makes
//! small pictures of them. So nothing the file could have written reaches the window: what comes
//! out of the first is colours and loudness, whatever its bytes are.
use crate::{
    film::{self, FFMPEG, FFPROBE, words},
    photo::Unread,
};
use jsr_sys::INPUT;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Child, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, sync_channel},
    time::{Duration, Instant},
};

/// Pictures a second, whatever the file has.
pub const PICTURES: u32 = 30;
/// Samples a second, for the left and the right ear in turn, two bytes each.
pub const RATE: u32 = 48_000;
/// Parts a second. The first one is what a person waits for after pressing Play.
pub const PARTS: u32 = 2;
const SOUND_BYTES: usize = (RATE / PARTS) as usize * 4;
const PART_PICTURES: usize = (PICTURES / PARTS) as usize;
/// The containers it may open. Without this list a file could be a playlist of other files.
const FORMATS: &str = "aac,aiff,amr,asf,avi,flac,matroska,mov,mp3,mpeg,mpegts,mpegvideo,ogg,wav";
/// Points of one picture at most: as many as 1280 x 720.
pub const POINTS: u64 = 1280 * 720;
const MEMORY_BYTES: u64 = 4 << 30;
/// A person can let a long recording run all day; one that stands still uses none of it.
const WORK_SECONDS: u64 = 24 * 3600;
/// A part that takes longer than this never comes.
const PATIENCE: Duration = Duration::from_secs(20);
const PROBE: Duration = Duration::from_secs(10);
const PICTURE_BYTES: usize = 4 << 20;

/// What a file says of itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    /// None where the file does not say it, as some that a browser recorded.
    pub seconds: Option<f64>,
    pub pictures: bool,
    pub sound: bool,
}

/// Whether this system can play anything here now, and else why not.
pub fn lacks() -> Option<String> {
    film::lacks()
}

/// Why it can't be played.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// Something this computer lacks; in words.
    Lacks(String),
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

pub fn about(file: &File) -> Result<About, Failed> {
    if let Some(why) = lacks() {
        return Err(Failed::Lacks(why));
    }
    let args = words(&[
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        FORMATS,
        "-show_entries",
        "stream=codec_type:stream_disposition=attached_pic:format=duration",
        "-of",
        "flat",
        INPUT,
    ]);
    let said = film::run(FFPROBE, &args, file, 65_536, PROBE, &|_| false)?;
    let about = described(&String::from_utf8_lossy(&said));
    if !about.pictures && !about.sound {
        return Err(Failed::Refused);
    }
    Ok(about)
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

/// The picture at a second, upright and in the shape it is played in. `stop`: nobody waits for it
/// any more.
pub fn still(file: &File, second: f64, stop: &dyn Fn() -> bool) -> Result<Still, Failed> {
    let most = POINTS as usize * 3 + 64;
    // The last picture can stand long before the end; then the one before is what is seen there.
    for exact in ["-accurate_seek", "-noaccurate_seek"] {
        let less = format!("min(1,sqrt({POINTS}/(iw*sar*ih)))");
        // An even number of points each way, as the pictures that move need it.
        let scale = format!(
            "scale=w='max(2,2*trunc(iw*sar*{less}/2))':h='max(2,2*trunc(ih*{less}/2))',setsar=1,format=rgb24"
        );
        let at = at(second);
        let args = [
            &["-nostdin", "-filter_threads", "1"][..],
            &["-protocol_whitelist", "file", "-format_whitelist", FORMATS],
            &[exact, "-ss", &at, "-i", INPUT],
            &["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &scale],
            &film::PICTURE,
            &["pipe:1"],
        ]
        .concat();
        let bytes = film::run(FFMPEG, &words(&args), file, most, PATIENCE, &|_| stop())?;
        if !bytes.is_empty() {
            return plain(bytes).ok_or(Failed::Refused);
        }
    }
    Err(Failed::Refused)
}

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

fn at(second: f64) -> String {
    let second = if second.is_finite() { second } else { 0.0 };
    format!("{:.3}", second.max(0.0))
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
    programs: Vec<Child>,
    pictures: Option<Receiver<Vec<Vec<u8>>>>,
    sound: Option<Receiver<Vec<u8>>>,
}

impl Playing {
    /// From this second on. `size` is that of a `still` of the same file, for a video.
    pub fn start(
        file: &File,
        second: f64,
        size: Option<(u32, u32)>,
        sound: bool,
    ) -> Result<Self, String> {
        let mut playing = Self {
            programs: Vec::new(),
            pictures: None,
            sound: None,
        };
        let from = at(second);
        let input = [
            &["-nostdin", "-protocol_whitelist", "file"][..],
            &["-format_whitelist", FORMATS, "-ss", &from, "-i", INPUT],
        ]
        .concat();
        if let Some((w, h)) = size {
            let seen = format!(
                "fps={PICTURES}:start_time=0,scale={w}:{h}:out_color_matrix=bt601:out_range=full,setsar=1,format=yuvj420p"
            );
            let args = [
                // The later one counts: one at a time is too slow for the largest videos.
                &["-threads", "2"][..],
                &input,
                &["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &seen],
                &["-threads", "1", "-f", "rawvideo", "pipe:1"],
            ]
            .concat();
            let bare = playing.begin(jsr_sys::sealed_over(
                Path::new(FFMPEG),
                &words(&args),
                file,
                MEMORY_BYTES,
                WORK_SECONDS,
            )?)?;
            let (size, many) = (format!("{w}x{h}"), PICTURES.to_string());
            let args = [
                &["-nostdin", "-protocol_whitelist", "pipe"][..],
                &["-f", "rawvideo", "-pixel_format", "yuvj420p"],
                &["-video_size", &size, "-framerate", &many, "-i", "pipe:0"],
                &["-q:v", "4", "-threads", "1", "-f", "mjpeg", "pipe:1"],
            ]
            .concat();
            let made = playing.begin(jsr_sys::sealed_from(
                Path::new(FFMPEG),
                &words(&args),
                &bare,
                MEMORY_BYTES,
                WORK_SECONDS,
            )?)?;
            playing.pictures = Some(ahead(made, |from| {
                let mut all = Vec::new();
                while all.len() < PART_PICTURES
                    && let Some(one) = picture(from)
                {
                    all.push(one);
                }
                (!all.is_empty()).then_some(all)
            })?);
        }
        if sound {
            let rate = RATE.to_string();
            // Sound that begins later than the pictures, or has gaps, keeps its time.
            let kept = format!("aresample={RATE}:async=1:first_pts=0");
            let args = [
                &input[..],
                &["-map", "0:a:0", "-vn", "-sn", "-dn", "-af", &kept],
                &["-ac", "2", "-ar", &rate, "-threads", "1"],
                &["-f", "s16le", "pipe:1"],
            ]
            .concat();
            let bare = playing.begin(jsr_sys::sealed_over(
                Path::new(FFMPEG),
                &words(&args),
                file,
                MEMORY_BYTES,
                WORK_SECONDS,
            )?)?;
            playing.sound = Some(ahead(bare, |from| {
                let mut all = Vec::new();
                from.take(SOUND_BYTES as u64).read_to_end(&mut all).ok()?;
                all.truncate(all.len() / 4 * 4);
                (!all.is_empty()).then_some(all)
            })?);
        }
        Ok(playing)
    }

    fn begin(&mut self, mut command: std::process::Command) -> Result<File, String> {
        let mut child = jsr_sys::no_window(&mut command)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{FFMPEG}: {e}"))?;
        let out = child.stdout.take();
        self.programs.push(child);
        Ok(whole(out.ok_or("no output")?))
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

#[cfg(unix)]
fn whole(out: std::process::ChildStdout) -> File {
    File::from(std::os::fd::OwnedFd::from(out))
}
#[cfg(windows)]
fn whole(out: std::process::ChildStdout) -> File {
    File::from(std::os::windows::io::OwnedHandle::from(out))
}

/// Reads two parts ahead on a thread of its own, which ends with the program or its listener.
fn ahead<T: Send + 'static>(
    from: File,
    mut next: impl FnMut(&mut BufReader<File>) -> Option<T> + Send + 'static,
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

/// One finished picture. Inside of one its two last bytes never stand side by side.
fn picture(from: &mut BufReader<File>) -> Option<Vec<u8>> {
    let mut one = Vec::new();
    loop {
        let n = from.read_until(0xd9, &mut one).ok()?;
        if n == 0 || one.len() > PICTURE_BYTES {
            return None;
        }
        if one.ends_with(&[0xff, 0xd9]) {
            return Some(one);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

/// These need `ffmpeg` and `bwrap`, as playing does, and end early without them. The small files
/// are made by `ffmpeg` itself.
#[cfg(test)]
#[cfg(target_os = "linux")]
mod played {
    use super::*;
    use std::{path::PathBuf, process::Command};

    struct Files(PathBuf);
    impl Files {
        fn new(name: &str) -> Option<Self> {
            let folder =
                std::env::temp_dir().join(format!("jsr-playing-{name}-{}", std::process::id()));
            lacks().is_none().then(|| {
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
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Two seconds of red without a sound, then two of blue with one.
    const FILM: &str = "-f lavfi -i color=red:s=128x64:d=2:r=25 -f lavfi -i color=blue:s=128x64:d=2:r=25 -f lavfi -i sine=d=2:r=48000 -filter_complex [0:v][1:v]concat=n=2[v];[2:a]adelay=2000:all=1[a] -map [v] -map [a] -c:v mpeg4 -q:v 2 -c:a aac";

    fn all(playing: &Playing) -> Vec<Part> {
        let mut parts = Vec::new();
        loop {
            let part = playing.next(&|| false).expect("in time");
            if part == Part::default() {
                return parts;
            }
            parts.push(part);
        }
    }
    fn loud(sound: &[u8]) -> bool {
        let (samples, _) = sound.as_chunks::<2>();
        samples.iter().any(|s| i16::from_le_bytes(*s).abs() > 500)
    }

    #[test]
    fn a_video_plays_from_the_second_asked_for_with_its_sound_at_its_time() {
        let Some(files) = Files::new("film") else {
            return;
        };
        let film = files.make("a.mp4", FILM);
        let about = about(&film).unwrap();
        assert!(about.pictures && about.sound);
        assert!((about.seconds.unwrap() - 4.0).abs() < 0.2, "{about:?}");
        let (w, h, red) = still(&film, 0.5, &|| false).unwrap();
        assert_eq!((w, h, red.len()), (128, 64, 128 * 64 * 3));
        assert!(red[0] > 200 && red[2] < 60, "{:?}", &red[..3]);
        let blue = still(&film, 3.0, &|| false).unwrap().2;
        assert!(blue[2] > 200 && blue[0] < 60, "{:?}", &blue[..3]);
        // The very end still shows the last picture.
        assert!(still(&film, 4.0, &|| false).is_ok());

        let parts = all(&Playing::start(&film, 0.0, Some((w, h)), true).unwrap());
        assert!((8..=9).contains(&parts.len()), "{}", parts.len());
        let pictures: usize = parts.iter().map(|p| p.pictures.len()).sum();
        assert!((118..=122).contains(&pictures), "{pictures}");
        let jpeg = |p: &Vec<u8>| p.starts_with(&[0xff, 0xd8]) && p.ends_with(&[0xff, 0xd9]);
        assert!(parts.iter().flat_map(|p| &p.pictures).all(jpeg));
        assert!(!loud(&parts[1].sound) && loud(&parts[5].sound));
        // From the middle on it is loud at once.
        let parts = all(&Playing::start(&film, 2.5, Some((w, h)), true).unwrap());
        assert!((3..=4).contains(&parts.len()), "{}", parts.len());
        assert!(loud(&parts[0].sound));
    }

    #[test]
    fn a_recording_plays_without_pictures_and_what_is_neither_is_refused() {
        let Some(files) = Files::new("sound") else {
            return;
        };
        let voice = files.make("a.ogg", "-f lavfi -i sine=d=3:r=16000 -c:a libopus");
        let about = about(&voice).unwrap();
        assert!(!about.pictures && about.sound);
        let parts = all(&Playing::start(&voice, 1.0, None, true).unwrap());
        let bytes: usize = parts.iter().map(|p| p.sound.len()).sum();
        let seconds = bytes as f64 / f64::from(RATE * 4);
        assert!((seconds - 2.0).abs() < 0.1, "{seconds}");
        assert!(parts.iter().all(|p| p.pictures.is_empty()));
        let list = files.0.join("list.mp4");
        std::fs::write(&list, "ffconcat version 1.0\nfile 'a.ogg'\n").unwrap();
        let noise = files.0.join("noise.mp4");
        std::fs::write(
            &noise,
            [b"\0\0\0\x18ftypmp42".as_slice(), &[9; 5000]].concat(),
        )
        .unwrap();
        for path in [list, noise] {
            let file = File::open(&path).unwrap();
            let got = super::about(&file);
            assert_eq!(got, Err(Failed::Refused), "{path:?}");
        }
    }

    #[test]
    fn its_programs_stand_still_until_a_part_is_taken_and_end_with_it() {
        let Some(files) = Files::new("still") else {
            return;
        };
        let film = files.make(
            "long.mp4",
            "-f lavfi -i testsrc=s=320x180:d=60:r=30 -c:v mpeg4",
        );
        let playing = Playing::start(&film, 0.0, Some((320, 180)), false).unwrap();
        assert_eq!(
            playing.next(&|| false).unwrap().pictures.len(),
            PART_PICTURES
        );
        let ids: Vec<_> = playing.programs.iter().map(Child::id).collect();
        let children = |id: u32| {
            std::fs::read_to_string(format!("/proc/{id}/task/{id}/children")).unwrap_or_default()
        };
        // bwrap, its first process inside, and the program.
        let mut inside: Vec<u32> = ids.clone();
        for _ in 0..3 {
            let more: Vec<u32> = inside
                .iter()
                .flat_map(|id| {
                    children(*id)
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .filter_map(|id| id.parse().ok())
                .collect();
            inside.extend(more.into_iter().filter(|id| !ids.contains(id)));
        }
        inside.sort_unstable();
        inside.dedup();
        assert!(inside.len() >= 4, "{inside:?}");
        let worked = || -> u64 {
            let ticks = |id: &u32| {
                let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).unwrap_or_default();
                let after = stat.rsplit(") ").next().unwrap_or_default().to_owned();
                let field = |n| after.split(' ').nth(n).and_then(|t: &str| t.parse().ok());
                field(11).unwrap_or(0) + field(12).unwrap_or(0)
            };
            inside.iter().map(ticks).sum()
        };
        std::thread::sleep(Duration::from_millis(700));
        let before = worked();
        std::thread::sleep(Duration::from_millis(500));
        assert!(worked() - before <= 1, "it goes on although nobody listens");
        drop(playing);
        let gone = |id: &u32| {
            std::fs::read_to_string(format!("/proc/{id}/stat"))
                .map_or(true, |stat| stat.contains(") Z "))
        };
        for _ in 0..40 {
            if inside.iter().all(gone) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("a program outlived it: {inside:?}");
    }
}
