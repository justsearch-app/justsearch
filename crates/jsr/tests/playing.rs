//! What the window plays, through the real programs: on Windows this program's own closed-off
//! helper over the media parts of Windows, on Linux the system's `ffmpeg` and `bwrap` (without
//! them these tests end early there).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_scans::{
    Bounds,
    drawing::{Drawing, Page},
    film::KIND,
    playing::{Failed, Part, Playing, RATE, Source, about, still},
};
use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
};

fn source(path: &Path) -> Source {
    Source {
        file: File::open(path).unwrap(),
        // Built elsewhere for Windows, this path has no drive: the closed-off start wants one.
        helper: std::path::absolute(env!("CARGO_BIN_EXE_jsr")).unwrap(),
    }
}

/// A film that lies on its side: a second of red beside blue, silent, then a second of green with
/// a tone. Turned as it says, the red is above.
fn film() -> Option<Source> {
    let source =
        source(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/red-blue-green.mp4"));
    match about(&source) {
        Err(Failed::Lacks(why)) if cfg!(target_os = "linux") => {
            eprintln!("left out: {why}");
            None
        }
        about => {
            let about = about.expect("a film");
            assert!(about.pictures && about.sound);
            assert!((about.seconds.unwrap() - 2.).abs() < 0.1, "{about:?}");
            Some(source)
        }
    }
}

fn all(playing: &Playing) -> Vec<Part> {
    let parts = std::iter::from_fn(|| playing.next(&|| false));
    parts.take_while(|part| *part != Part::default()).collect()
}
fn loud(sound: &[u8]) -> bool {
    let (samples, _) = sound.as_chunks::<2>();
    samples
        .iter()
        .any(|s| i16::from_le_bytes(*s).unsigned_abs() > 3000)
}

#[test]
fn a_film_from_a_phone_stands_upright_in_its_own_colours_and_keeps_its_sound_in_time() {
    let Some(film) = film() else { return };
    let near =
        |seen: &[u8], meant: [u8; 3]| seen.iter().zip(meant).all(|(a, b)| a.abs_diff(b) < 24);
    let (red, green, blue) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
    for (second, above, below) in [
        (0., red, blue),
        (0.7, red, blue),
        (1.5, green, green),
        (2., green, green),
    ] {
        let (w, h, rgb) = still(&film, second, &|| false).expect("a picture");
        assert_eq!((w, h, rgb.len()), (64, 128, 64 * 128 * 3));
        let at = |x: usize, y: usize| &rgb[(y * 64 + x) * 3..][..3];
        assert!(
            near(at(32, 20), above) && near(at(32, 108), below),
            "{second}: {:?} {:?}",
            at(32, 20),
            at(32, 108)
        );
    }
    let parts = all(&Playing::start(&film, 0., Some((64, 128)), true).unwrap());
    let pictures: Vec<_> = parts.iter().flat_map(|p| &p.pictures).collect();
    assert!((57..=61).contains(&pictures.len()), "{}", pictures.len());
    for one in &pictures {
        let seen = jsr_pictures::shown(one, jsr_pictures::Settings::default()).expect("a JPEG");
        assert_eq!((seen.width, seen.height), (64, 128));
    }
    let bytes: usize = parts.iter().map(|p| p.sound.len()).sum();
    assert!(
        (bytes as f64 / f64::from(RATE * 4) - 2.).abs() < 0.1,
        "{bytes}"
    );
    assert!(!loud(&parts[0].sound) && loud(&parts[2].sound));
    // From the middle on it is heard at once, and the last picture is still there.
    let parts = all(&Playing::start(&film, 1.5, Some((64, 128)), true).unwrap());
    assert!(
        loud(&parts[0].sound) && (13..=16).contains(&parts[0].pictures.len()),
        "{}",
        parts[0].pictures.len()
    );
}

/// What its card and the search take of it: through the same reader, then the one of pictures.
#[test]
fn a_film_shows_its_moments_upright_on_a_card_and_to_the_search() {
    let Some(film) = film() else { return };
    // One with a sound that nothing here reads shows as much.
    let mute = std::env::temp_dir().join(format!("jsr-mute-{}.mp4", std::process::id()));
    let mut bytes = Vec::new();
    // Its helper has read it, on Windows through this very handle.
    (&film.file).rewind().unwrap();
    film.file
        .try_clone()
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    (&film.file).rewind().unwrap();
    let sound = bytes.windows(4).position(|name| name == b"mp4a").unwrap();
    bytes[sound..sound + 4].copy_from_slice(b"none");
    std::fs::write(&mute, bytes).unwrap();
    for film in [film, source(&mute)] {
        shows_its_moments(film);
    }
    std::fs::remove_file(&mute).unwrap();
}

fn shows_its_moments(film: Source) {
    let command = [film.helper.into_os_string(), "helper".into()];
    let bounds = Bounds {
        file_bytes: 48 << 20,
        chars: 1_000_000,
        memory_bytes: 512 << 20,
        ms: 60_000,
        pixels: 1_000_000,
    };
    let drawing = Drawing::open(film.file, [0; 32], KIND, &command, bounds, 1_000_000);
    let mut drawing = drawing.unwrap().unwrap().with_display_color();
    assert_eq!(drawing.start(|_| {}).unwrap(), Ok(()));
    assert!((drawing.seconds().unwrap() - 2.).abs() < 0.1);
    let (red, green, blue) = (0, 1, 2);
    for (n, above, below) in [
        (1, red, blue),
        (2, red, blue),
        (3, green, green),
        (4, green, green),
    ] {
        let frame = drawing.frame(n).unwrap();
        let Page::Pixels(page) = &frame.page else {
            panic!("{n}: {:?}", frame.page)
        };
        assert_eq!((page.width, page.height), (64, 128));
        let rgb = frame.rgb.unwrap();
        for (y, strong) in [(20, above), (108, below)] {
            let at = &rgb[(y * 64 + 32) * 3..][..3];
            let most = (0..3).max_by_key(|&k| at[k]).unwrap();
            assert!(most == strong && at[most] > 200, "{n} at {y}: {at:?}");
        }
    }
}

/// Its head knows only the first piece. Paused in a later one it has to go on from there.
#[test]
fn a_film_written_in_pieces_goes_on_from_any_place() {
    let Some(_) = film() else { return };
    let film =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/red-blue-green-in-pieces.mp4");
    let film = source(&film);
    let known = about(&film).unwrap();
    assert!(known.pictures && known.sound);
    assert_eq!(known.seconds.is_none(), cfg!(windows), "{known:?}");
    for (second, pictures) in [(0., 57..=61), (1.5, 13..=16)] {
        let parts = all(&Playing::start(&film, second, Some((64, 128)), true).unwrap());
        let seen: usize = parts.iter().map(|part| part.pictures.len()).sum();
        assert!(pictures.contains(&seen), "from {second}: {seen}");
        assert_eq!(loud(&parts[0].sound), second > 1., "from {second}");
    }
}

#[test]
fn what_is_neither_a_film_nor_a_recording_is_refused() {
    let Some(_) = film() else { return };
    let folder = std::env::temp_dir().join(format!("jsr-playing-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let bytes =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/red-blue-green.mp4"))
            .unwrap();
    let mut noise = bytes.clone();
    noise[8..]
        .iter_mut()
        .enumerate()
        .for_each(|(n, b)| *b = ((n * 7919) >> 3) as u8);
    for (name, bytes) in [
        ("noise.mp4", &noise[..]),
        ("empty.mp4", &[]),
        ("words.wav", b"only words"),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(about(&source(&path)), Err(Failed::Refused), "{name}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The helper that plays has rights that a document reader lacks. None of them opens anything of
/// the person's.
#[cfg(all(windows, feature = "planted"))]
#[test]
fn what_plays_reaches_no_other_file_no_folder_and_no_network() {
    let home = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let name = format!("jsr-walls-{}", std::process::id());
    std::fs::write(home.join(&name), "secret").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let film = film().unwrap();
    let mut command = jsr_sys::document_helper_command(film.helper.as_os_str(), &["helper".into()]);
    command.args(["media", "walls", &name, &port]);
    let mut child = jsr_sys::spawn_player(&command, film.file).unwrap();
    let mut said = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut said)
        .unwrap();
    child.wait().unwrap();
    // The same steps from here, where nothing is closed off, all succeed.
    let open = jsr::walls(&name, &port);
    std::fs::remove_file(home.join(&name)).unwrap();
    let _ = std::fs::remove_file(home.join(name + "-new"));
    assert_eq!(
        open,
        "read true, list true, write true, connect true, start true"
    );
    assert_eq!(
        said,
        "read false, list false, write false, connect false, start false"
    );
}
