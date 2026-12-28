//! Videos in a folder of small text files: the first byte says what a frame shows.
use super::*;
use std::io::Read as _;

const DAMAGED: u8 = b'd';
const NO_PICTURES: u8 = b'n';
const UNDECODABLE: u8 = b'u';
/// The model fails on every frame of this one.
const FATAL: u8 = b'f';
/// Written to while its third frame is drawn.
const WRITTEN: u8 = b'w';
/// Long enough for 12 frames, and one that is also written to while its seventh is drawn.
const LASTS: u8 = b'l';
const LASTS_WRITTEN: u8 = b'm';
/// Its drive does not answer in time.
const SLOW: u8 = b'z';

#[derive(Default)]
struct Told {
    now: u8,
    root: PathBuf,
    /// Every film taken up, and every frame drawn or shown to the model.
    opened: Vec<u8>,
    drawn: Vec<(u8, u32)>,
    asked: Vec<(u8, u8)>,
    all_fail: bool,
    decoder_gone: bool,
    drive_slow: bool,
    at_once: usize,
    /// The slice is over after so many frames.
    most: Option<(usize, Rc<Slice>)>,
}

impl Eyes for Told {
    fn pixels(&mut self, _: File, content: Content) -> Result<Shown> {
        // A picture, told apart from every film.
        Ok(Shown::Pixels(64, 64, [b'P', content[0], 0].repeat(4096)))
    }
    fn film(&mut self, mut file: File) -> Result<std::result::Result<f64, String>> {
        let mut text = String::new();
        std::io::Seek::rewind(&mut file)?;
        file.read_to_string(&mut text)?;
        self.now = text.as_bytes()[0];
        self.opened.push(self.now);
        Ok(match self.now {
            UNDECODABLE => Err(film::NO_DECODER.into()),
            SLOW => Err(film::SLOW.into()),
            LASTS if self.drive_slow => Err(film::SLOW.into()),
            LASTS | LASTS_WRITTEN if self.decoder_gone => Err(film::NO_DECODER.into()),
            LASTS | LASTS_WRITTEN => Ok(200.0),
            b'h' => Ok(3600.0),
            _ => Ok(80.0),
        })
    }
    fn frame(&mut self, n: u32) -> Result<Shown> {
        self.drawn.push((self.now, n));
        if let Some((most, slice)) = &self.most
            && self.drawn.len() > *most
        {
            slice.test_expire();
        }
        if self.now == WRITTEN && n == 3 || self.now == LASTS_WRITTEN && n == 7 {
            std::fs::write(self.root.join("a.mp4"), "x another film")?;
        }
        Ok(match self.now {
            DAMAGED => Shown::Nothing("failed"),
            NO_PICTURES => Shown::Nothing(NO_PICTURE),
            _ => Shown::Pixels(64, 64, [self.now, n as u8, 0].repeat(4096)),
        })
    }
    fn at_once(&self) -> usize {
        self.at_once.max(1)
    }
    fn directions(&mut self, pictures: &[Passage<'_>], _: Instant) -> Asked {
        let mut rows = Vec::new();
        for picture in pictures {
            let Passage::Picture(_, _, rgb) = picture else {
                return Err(Failure::Broken("no picture".into()));
            };
            self.asked.push((rgb[0], rgb[1]));
            if self.all_fail || rgb[0] == FATAL {
                return Err(Failure::Broken("ended".into()));
            }
            let mut row = [0.0; jsr_look::DIMENSIONS];
            row[usize::from(rgb[1])] = 1.0;
            rows.push(row);
        }
        Ok(rows)
    }
}

struct Shelf {
    root: PathBuf,
    folder: Folder,
    engine: Engine,
}

impl Shelf {
    fn new(name: &str) -> Result<Self> {
        let root = std::env::temp_dir().join(format!("jsr-film-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        // A walk takes a folder only by its real path.
        let root = root.canonicalize()?;
        Ok(Self {
            folder: Folder {
                path: root.as_os_str().as_encoded_bytes().to_vec(),
                ..folder()
            },
            root,
            engine: engine()?,
        })
    }

    /// `seconds` is when the file was made.
    fn put(&self, name: &str, text: &str, seconds: u64) -> Result<()> {
        let path = self.root.join(name);
        std::fs::write(&path, text)?;
        let time = UNIX_EPOCH + Duration::from_secs(1_000_000_000 + seconds);
        Ok(File::options().write(true).open(path)?.set_modified(time)?)
    }

    fn walk(&mut self, light: bool) -> Result<Rc<Slice>> {
        let slice = slice(&mut self.engine, light, LONG)?;
        self.engine.pictures = Met::default();
        let mut folder = self.folder.clone();
        let out = &mut std::io::sink();
        self.engine.walk(0, &mut folder, &FolderSource, out)?;
        self.engine.commit(out)?;
        Ok(slice)
    }

    fn look(&mut self, slice: &Slice, told: &mut Told) -> Result<bool> {
        let folders = [self.folder.clone()];
        self.engine.look_at_pictures(
            slice,
            &folders,
            &FolderSource,
            Some(told),
            &mut std::io::sink(),
        )
    }

    /// The further places of long videos; whether nothing is left to do, and what still waits.
    fn closer(&mut self, slice: &Slice, told: &mut Told, turn: bool) -> Result<(bool, u64)> {
        let folders = [self.folder.clone()];
        let out = &mut std::io::sink();
        let engine = &mut self.engine;
        let done = engine.look_at_scenes(slice, &folders, &FolderSource, Some(told), turn, out)?;
        Ok((done, slice.facts().waiting_scenes))
    }

    fn run(&mut self, told: &mut Told) -> Result<crate::RunFacts> {
        let slice = self.walk(false)?;
        self.look(&slice, told)?;
        Ok(slice.facts())
    }

    fn place(&self, name: &str) -> Result<Place> {
        self.engine
            .load_place(&model::place_key(1, name.as_bytes()))
    }

    fn part(&self, name: &str, part: &str) -> Result<String> {
        let served = self
            .place(name)?
            .served
            .ok_or_else(|| damage("not served"))?;
        let answer = stored_answer(self.engine.writer.reader(), &served.record)?;
        Ok(answer.string(part)?.unwrap_or_default().to_owned())
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const FOUR: [u8; 4] = [1, 2, 3, 4];

#[test]
fn every_video_is_looked_at_once_by_four_frames_the_newest_first() -> Result<()> {
    let mut shelf = Shelf::new("once")?;
    shelf.put("early.MP4", "a old", 1)?;
    shelf.put("new.mkv", "b new", 9)?;
    shelf.put("notes.xyz", "c no video", 20)?;
    let mut told = Told::default();
    assert_eq!(shelf.run(&mut told)?.waiting_looks, 0);
    let expected: Vec<_> = b"ba"
        .iter()
        .flat_map(|film| FOUR.map(|n| (*film, n)))
        .collect();
    assert_eq!(told.asked, expected);
    let place = shelf.place("new.mkv")?;
    // No word of it is known, and nothing is wrong with it.
    assert_eq!((&*place.kind, &*place.outcome), (FILM, "unread-kind"));
    assert_eq!(shelf.part("new.mkv", "field-video")?, "seconds 80.000");
    assert_eq!(shelf.place("notes.xyz")?.kind, "unread-kind");
    let content = place.served.map(|served| served.fingerprint);
    let content = Content::try_from(content.unwrap_or_default()).unwrap_or_default();
    for n in 1..=FRAMES {
        assert!(shelf.engine.has_look(content, n)?, "{n}");
    }

    // Copied, moved and touched: the same video is not looked at again.
    shelf.put("copy.avi", "b new", 3)?;
    std::fs::rename(shelf.root.join("early.MP4"), shelf.root.join("moved.mp4"))?;
    shelf.put("new.mkv", "b new", 12)?;
    let mut told = Told::default();
    assert_eq!(shelf.run(&mut told)?.waiting_looks, 0);
    assert!(told.asked.is_empty(), "{:?}", told.asked);
    for name in ["copy.avi", "moved.mp4", "new.mkv"] {
        assert_eq!(shelf.place(name)?.kind, FILM, "{name}");
    }
    let mut told = Told::default();
    shelf.run(&mut told)?;
    assert!(told.opened.is_empty());
    Ok(())
}

#[test]
fn pictures_and_videos_take_turns_by_age_and_each_counts_once() -> Result<()> {
    let mut shelf = Shelf::new("turns")?;
    shelf.put("middle.mp4", "a", 5_000)?;
    for light in [true, false] {
        let slice = shelf.walk(light)?;
        for (name, content, time) in [("old.jpg", 5, 1), ("new.jpg", 6, 9)] {
            let mtime = (1_000_000_000 + time * 1_000) * 1_000_000_000;
            meet(&mut shelf.engine, name, content, mtime, "picture")?;
            std::fs::write(shelf.root.join(name), name)?;
        }
        let mut told = Told::default();
        shelf.look(&slice, &mut told)?;
        let waiting = slice.facts().waiting_looks;
        if light {
            assert_eq!((waiting, told.opened.len()), (3, 0));
        } else {
            let film = FOUR.map(|n| (b'a', n));
            assert_eq!(waiting, 0);
            assert_eq!(told.asked, [&[(b'P', 6)], &film[..], &[(b'P', 5)]].concat());
        }
    }
    Ok(())
}

/// Pictures drawn before a video that must wait still reach the model.
#[test]
fn a_video_nothing_decodes_waits_with_the_reason_and_is_not_read() -> Result<()> {
    let mut shelf = Shelf::new("waits")?;
    shelf.put("a.wmv", "u", 1)?;
    for _ in 0..2 {
        let slice = shelf.walk(false)?;
        meet(&mut shelf.engine, "new.jpg", 6, i128::MAX, "picture")?;
        std::fs::write(shelf.root.join("new.jpg"), "p")?;
        let mut told = Told {
            at_once: 4,
            ..Told::default()
        };
        assert!(shelf.look(&slice, &mut told)?, "nothing left for this run");
        let facts = slice.facts();
        assert_eq!(facts.waiting_looks, 0, "no work left");
        assert_eq!(facts.stopped[&WorkStage::Looks], film::NO_DECODER);
        assert_eq!((told.opened.len(), told.drawn.len()), (1, 0));
        assert!(shelf.engine.has_look([6; 32], 1)?);
        let place = shelf.place("a.wmv")?;
        assert_eq!((&*place.kind, place.served), ("unread-kind", None));
    }
    Ok(())
}

/// A drive that wakes up or is far away is no damage of the file.
#[test]
fn a_video_that_is_not_opened_in_time_waits_and_a_few_of_them_end_the_tries_of_a_run() -> Result<()>
{
    assert_eq!(must_wait(&Refused::Timeout).as_deref(), Some(film::SLOW));
    assert_eq!(
        must_wait(&Refused::NoReader("x".into())).as_deref(),
        Some("x")
    );
    assert_eq!(must_wait(&Refused::Died), None);
    let mut shelf = Shelf::new("slow")?;
    for i in 0..20 {
        shelf.put(&format!("{i}.mp4"), &format!("z {i}"), i)?;
    }
    let mut told = Told::default();
    let facts = shelf.run(&mut told)?;
    assert_eq!(
        (told.opened.len(), told.drawn.len()),
        (6, 0),
        "a minute or two at most"
    );
    assert_eq!(facts.waiting_looks, 0, "no work left for this run");
    assert_eq!(facts.stopped[&WorkStage::Looks], film::SLOW);
    assert_eq!(shelf.place("0.mp4")?.kind, "unread-kind");
    Ok(())
}

#[test]
fn a_folder_full_of_videos_nothing_decodes_keeps_no_other_out_for_ever() -> Result<()> {
    let mut shelf = Shelf::new("behind")?;
    shelf.put("old.mp4", "a", 1)?;
    for i in 0..700 {
        shelf.put(&format!("new{i}.wmv"), "u", 1_000 + i)?;
    }
    let mut runs = 0;
    for number in 1..40 {
        let mut slice = shelf.walk(false)?;
        shelf.engine.slice = None;
        Rc::get_mut(&mut slice)
            .ok_or_else(|| damage("the slice is held elsewhere"))?
            .number = number;
        shelf.engine.slice = Some(slice.clone());
        let mut told = Told::default();
        assert!(shelf.look(&slice, &mut told)?);
        assert!(told.opened.len() <= 401, "{}", told.opened.len());
        runs = number;
        if shelf.place("old.mp4")?.kind == FILM {
            break;
        }
    }
    assert_eq!(shelf.place("old.mp4")?.kind, FILM, "after {runs} runs");
    Ok(())
}

#[test]
fn a_run_that_ends_in_the_middle_of_a_video_loses_no_frame() -> Result<()> {
    let mut shelf = Shelf::new("middle")?;
    shelf.put("a.mp4", "a", 1)?;
    let slice = shelf.walk(false)?;
    let mut told = Told {
        most: Some((2, slice.clone())),
        ..Told::default()
    };
    assert!(!shelf.look(&slice, &mut told)?);
    assert_eq!(slice.facts().waiting_looks, 1);
    assert_eq!(shelf.place("a.mp4")?.kind, "unread-kind");
    let mut later = Told::default();
    assert_eq!(shelf.run(&mut later)?.waiting_looks, 0);
    let both = [told.asked, later.asked].concat();
    assert_eq!(both, FOUR.map(|n| (b'a', n)), "each frame once");
    assert_eq!(shelf.place("a.mp4")?.kind, FILM);
    Ok(())
}

/// Four frames can take half a minute, and a killed run must not repeat them all.
#[test]
fn the_frames_of_a_video_are_saved_one_after_the_other() -> Result<()> {
    let mut shelf = Shelf::new("saved")?;
    shelf.put("a.mp4", "a", 1)?;
    let slice = shelf.walk(false)?;
    shelf.engine.options.commit_bytes = 1;
    let before = shelf.engine.writer.commit_number();
    shelf.look(&slice, &mut Told::default())?;
    let saved = shelf.engine.writer.commit_number() - before;
    assert!(saved >= u64::from(FRAMES), "{saved}");
    Ok(())
}

#[test]
fn a_damaged_video_and_one_without_a_picture_are_settled_with_the_reason() -> Result<()> {
    let mut shelf = Shelf::new("settled")?;
    shelf.put("d.mp4", "d", 1)?;
    shelf.put("n.mp4", "n", 2)?;
    for pass in 0..2 {
        let mut told = Told::default();
        assert_eq!(shelf.run(&mut told)?.waiting_looks, 0);
        assert!(told.asked.is_empty());
        assert_eq!(told.opened.len(), if pass == 0 { 2 } else { 0 });
    }
    let damaged = shelf.place("d.mp4")?;
    assert_eq!(
        (&*damaged.kind, &*damaged.outcome),
        (FILM, "failed no frame of this video can be read")
    );
    assert_eq!(shelf.place("n.mp4")?.outcome, "unread-kind");
    Ok(())
}

#[test]
fn a_changed_video_is_a_name_again_until_it_is_looked_at() -> Result<()> {
    let mut shelf = Shelf::new("changed")?;
    shelf.put("a.mp4", "a", 1)?;
    shelf.run(&mut Told::default())?;
    // Without the model the looks stay as long as the file does.
    let model = shelf.engine.options.look.take();
    shelf.walk(false)?;
    assert_eq!(shelf.place("a.mp4")?.kind, FILM);
    assert!(shelf.engine.pictures.films.is_empty());
    shelf.put("a.mp4", "b", 2)?;
    shelf.walk(false)?;
    let place = shelf.place("a.mp4")?;
    assert_eq!((&*place.kind, place.served), ("unread-kind", None));
    shelf.engine.options.look = model;
    let mut told = Told::default();
    shelf.run(&mut told)?;
    assert_eq!(told.asked, FOUR.map(|n| (b'b', n)));
    Ok(())
}

/// Two videos of one size and time swap their names: only their content tells.
#[test]
fn the_check_of_contents_puts_swapped_videos_right() -> Result<()> {
    let mut shelf = Shelf::new("swapped")?;
    shelf.engine.personal_form = true;
    shelf.put("a.mp4", "a", 1)?;
    shelf.put("b.mp4", "b", 1)?;
    shelf.run(&mut Told::default())?;
    let looked = |shelf: &Shelf, name: &str| -> Result<Vec<u8>> {
        Ok(shelf
            .place(name)?
            .served
            .ok_or_else(|| damage("not served"))?
            .fingerprint)
    };
    let (a, b) = (looked(&shelf, "a.mp4")?, looked(&shelf, "b.mp4")?);
    let at = |shelf: &Shelf, name| shelf.root.join(name);
    std::fs::rename(at(&shelf, "a.mp4"), at(&shelf, "c"))?;
    std::fs::rename(at(&shelf, "b.mp4"), at(&shelf, "a.mp4"))?;
    std::fs::rename(at(&shelf, "c"), at(&shelf, "b.mp4"))?;
    for name in ["a.mp4", "b.mp4"] {
        let key = model::place_key(1, name.as_bytes());
        let at = slice_work::check_time() - 15 * 86_400_000;
        shelf.engine.set_last_check(&key, at)?;
    }
    let slice = shelf.walk(false)?;
    shelf.engine.unchanged_count = 100_000;
    let (folders, out) = ([shelf.folder.clone()], &mut std::io::sink());
    shelf
        .engine
        .fingerprint_in_turn(&folders, &FolderSource, 0, out)?;
    // In the same run, and from the frames kept.
    let mut told = Told::default();
    shelf.look(&slice, &mut told)?;
    assert_eq!((looked(&shelf, "a.mp4")?, looked(&shelf, "b.mp4")?), (b, a));
    assert_eq!(shelf.place("a.mp4")?.kind, FILM);
    assert!(told.asked.is_empty());
    Ok(())
}

/// A frame drawn after the file was written to would be kept under the content before.
#[test]
fn a_video_written_to_meanwhile_keeps_no_frame_of_another() -> Result<()> {
    let mut shelf = Shelf::new("written")?;
    shelf.put("a.mp4", "w", 1)?;
    let mut told = Told {
        root: shelf.root.clone(),
        ..Told::default()
    };
    shelf.run(&mut told)?;
    assert_eq!(told.asked, [(WRITTEN, 1), (WRITTEN, 2)]);
    assert_eq!(shelf.place("a.mp4")?.kind, "unread-kind");
    let mut told = Told::default();
    assert_eq!(shelf.run(&mut told)?.waiting_looks, 0);
    assert_eq!(told.asked, FOUR.map(|n| (b'x', n)));
    Ok(())
}

#[test]
fn a_model_that_fails_on_one_video_looks_at_the_others_and_one_that_only_fails_stops() -> Result<()>
{
    let mut shelf = Shelf::new("fails")?;
    for (name, text, time) in [("bad.mp4", "f", 9), ("a.mp4", "a", 2), ("b.mp4", "b", 1)] {
        shelf.put(name, text, time)?;
    }
    let mut told = Told::default();
    let facts = shelf.run(&mut told)?;
    assert_eq!((facts.waiting_looks, facts.stopped.len()), (0, 0));
    assert_eq!(
        shelf.place("bad.mp4")?.outcome,
        "failed no frame of this video can be read"
    );
    assert_eq!(shelf.place("b.mp4")?.outcome, "unread-kind");

    for n in 0..5 {
        shelf.put(&format!("{n}.mp4"), &format!("c {n}"), n)?;
    }
    let mut told = Told {
        all_fail: true,
        ..Told::default()
    };
    let facts = shelf.run(&mut told)?;
    assert_eq!(facts.waiting_looks, 5, "none of them is to blame");
    assert!(told.opened.len() <= FAILURES);
    assert!(facts.stopped[&WorkStage::Looks].contains("ended"));
    Ok(())
}

#[path = "scenes_tests.rs"]
mod scenes_tests;
