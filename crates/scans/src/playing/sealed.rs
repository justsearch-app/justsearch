//! Playing on Linux: the system's `ffmpeg` reads the file, sealed off (`jsr_sys::sealed_over`), and
//! hands out bare samples. The window's own program makes small pictures of them.
use super::*;
use crate::film::{self, FFMPEG, FFPROBE, words};
use jsr_sys::INPUT;
use std::{path::Path, process::Stdio};

/// The containers it may open. Without this list a file could be a playlist of other files.
const FORMATS: &str = "aac,aiff,amr,asf,avi,flac,matroska,mov,mp3,mpeg,mpegts,mpegvideo,ogg,wav";
const MEMORY_BYTES: u64 = 4 << 30;
/// A person can let a long recording run all day; one that stands still uses none of it.
const WORK_SECONDS: u64 = 24 * 3600;

/// Whether this system can play anything here now, and else why not.
pub fn lacks() -> Option<String> {
    film::lacks()
}

pub fn about(Source { file, .. }: &Source) -> Result<About, Failed> {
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

/// The picture at a second, upright and in the shape it is played in. `stop`: nobody waits for it
/// any more.
pub fn still(
    Source { file, .. }: &Source,
    second: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Still, Failed> {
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

fn at(second: f64) -> String {
    let second = if second.is_finite() { second } else { 0.0 };
    format!("{:.3}", second.max(0.0))
}

pub(super) fn start(
    playing: &mut Playing,
    Source { file, .. }: &Source,
    second: f64,
    size: Option<(u32, u32)>,
    sound: bool,
) -> Result<(), String> {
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
        let bare = begin(
            playing,
            jsr_sys::sealed_over(
                Path::new(FFMPEG),
                &words(&args),
                file,
                MEMORY_BYTES,
                WORK_SECONDS,
            )?,
        )?;
        playing.pictures = Some(drawn(Box::new(bare), (w, h))?);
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
        let bare = begin(
            playing,
            jsr_sys::sealed_over(
                Path::new(FFMPEG),
                &words(&args),
                file,
                MEMORY_BYTES,
                WORK_SECONDS,
            )?,
        )?;
        playing.sound = Some(ahead(Box::new(bare), heard)?);
    }
    Ok(())
}

fn begin(playing: &mut Playing, mut command: std::process::Command) -> Result<File, String> {
    let mut child = jsr_sys::no_window(&mut command)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{FFMPEG}: {e}"))?;
    let out = child.stdout.take();
    playing.programs.push(child);
    Ok(File::from(std::os::fd::OwnedFd::from(
        out.ok_or("no output")?,
    )))
}

/// These need `ffmpeg` and `bwrap`, as playing does, and end early without them. The small files
/// are made by `ffmpeg` itself.
#[cfg(test)]
#[cfg(target_os = "linux")]
mod played {
    use super::*;
    use std::{path::PathBuf, process::Command};

    fn source(path: &Path) -> Source {
        Source {
            file: File::open(path).unwrap(),
            helper: PathBuf::new(),
        }
    }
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
        fn make(&self, name: &str, args: &str) -> Source {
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
            source(&path)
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
            let file = source(&path);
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
        let ids: Vec<_> = playing
            .programs
            .iter()
            .map(jsr_sys::ReaderChild::id)
            .collect();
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
        assert!(inside.len() >= 2, "{inside:?}");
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
