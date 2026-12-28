//! Photographed pages in a folder of small files: the first byte is the gray of the whole picture.
//! `w` (119) and every other letter is a photo, 255 a scan.
use super::*;
use jsr_scans::{
    cheap::{Cheap, Reading},
    drawing::{Page as Drawn, Pixels, Refused},
    runner::{Line, PageResult},
};
use jsr_store::memory::MemoryDisk;
use std::{cell::RefCell, rc::Rc, time::Instant};

/// The own reader finds no word in this one, fails on that one.
const WORDLESS: u8 = b'n';
const FATAL: u8 = b'f';
const SLOW: u8 = b's';

struct Pictures;
impl Readers for Pictures {
    fn read(&self, _: &[u8], _: &mut File, _: &str, _: &crate::Bounds) -> Result<HelperResult> {
        Ok(HelperResult::Answer(Answer {
            parts: vec![
                ("outcome".into(), b"no-text".to_vec()),
                ("to-recognize".into(), b"1\n".to_vec()),
            ],
        }))
    }
}
struct Draw;
struct Gray(u8);
impl Drawer<File> for Draw {
    type Pages = Gray;
    fn open(&self, mut file: File, _: [u8; 32], _: &str) -> jsr_scans::Result<Option<Gray>> {
        let mut byte = [0];
        std::io::Read::read_exact(&mut file, &mut byte)?;
        Ok(Some(Gray(byte[0])))
    }
}
impl jsr_scans::Pages for Gray {
    fn start(&mut self) -> jsr_scans::Result<std::result::Result<(), Refused>> {
        Ok(Ok(()))
    }
    fn page(&mut self, _: u64) -> jsr_scans::Result<Drawn> {
        Ok(Drawn::Pixels(Pixels {
            width: 8,
            height: 8,
            gray: vec![self.0; 64],
            notes: String::new(),
        }))
    }
}
fn line(text: String) -> Vec<Line> {
    vec![Line {
        text,
        corners: [[0.0, 0.0]; 4],
        confidence: 1.0,
    }]
}
struct Tesseract;
impl Cheap for Tesseract {
    fn maker(&self) -> std::result::Result<String, String> {
        let (version, data) = (jsr_scans::cheap::VERSION, "0".repeat(64));
        Ok(format!(
            "tesseract {version};program=5.5.0;language=eng;data={data};oem=1;psm=3"
        ))
    }
    fn read(&mut self, _: u32, _: u32, gray: &[u8], _: Option<u16>) -> Reading {
        let mut unsure = line(format!("poor {}", gray[0] as char));
        unsure[0].confidence = 0.5;
        Reading::Read(unsure)
    }
}
/// Which photos the own reader was asked for.
type Asked = Rc<RefCell<Vec<u8>>>;
struct Own(Asked);
impl Recognizer for Own {
    fn prepare(&mut self) -> std::result::Result<Option<PageResult>, String> {
        Ok(None)
    }
    fn recognize(
        &mut self,
        _: u32,
        _: u32,
        gray: &[u8],
    ) -> std::result::Result<PageResult, String> {
        self.0.borrow_mut().push(gray[0]);
        Ok(match gray[0] {
            FATAL => PageResult::Died,
            SLOW => PageResult::Timeout,
            WORDLESS => PageResult::Lines(Vec::new()),
            n => PageResult::Lines(line(format!("good {}", n as char))),
        })
    }
    fn previous_answer_failed(&self) -> bool {
        false
    }
    fn finish(&mut self) -> std::result::Result<bool, String> {
        Ok(true)
    }
    fn close(&mut self) -> std::result::Result<(), String> {
        Ok(())
    }
}

struct Album {
    root: PathBuf,
    engine: Engine,
}
impl Drop for Album {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn slice(ms: u64, light: bool, stops: &[(&str, usize)]) -> Result<Rc<Slice>> {
    let bounds = crate::RunBounds {
        slice_ms: ms,
        ..crate::RunBounds::default()
    };
    let stop = |&(reason, runs): &(&str, usize)| {
        let reason = reason.to_owned();
        (WorkStage::Photos, crate::PriorStop { reason, runs })
    };
    let stops = stops.iter().map(stop).collect();
    Slice::new(
        bounds,
        light,
        2,
        Instant::now(),
        stops,
        || false,
        |_| Ok(()),
    )
}
const LONG: u64 = 900_000;

impl Album {
    /// Pictures read by Tesseract, the first the oldest, on a computer that has the own reader's
    /// program but not its models.
    fn new(name: &str, pictures: &[(&str, u8)]) -> Result<Self> {
        let root = std::env::temp_dir().join(format!("jsr-photos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let root = root.canonicalize()?;
        for ((name, gray), days) in pictures.iter().zip(1..) {
            let path = root.join(name);
            std::fs::write(&path, [&[*gray], name.as_bytes()].concat())?;
            let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000 + days * 86_400);
            File::options()
                .write(true)
                .open(&path)?
                .set_modified(time)?;
        }
        let options = Options {
            route: jsr_scans::Route::Cheap,
            language: Some("eng".into()),
            tessdata: Some(root.join("tessdata")),
            second: Some(crate::SecondReader {
                models: root.join("model"),
                runtime: root.join("runtime"),
                runner: root.join("runner"),
            }),
            default_reading: true,
            scan_helpers: 0,
            ..Options::default()
        };
        let disk = Arc::new(MemoryDisk::new());
        let mut engine =
            Engine::on_disk_at(disk, options, Some(slice(LONG, false, &[])?), |_| Ok(()))?;
        engine.readers = Arc::new(Pictures);
        let mut album = Self { root, engine };
        album.run()?;
        Ok(album)
    }
    /// A whole run. The own reader's models are not there.
    fn run(&mut self) -> Result<crate::RunFacts> {
        self.run_in(&slice(LONG, false, &[])?)
    }
    fn run_in(&mut self, slice: &Rc<Slice>) -> Result<crate::RunFacts> {
        self.engine.slice = Some(Rc::clone(slice));
        let mut session = Session::<Own>::new(Box::new(|| Ok(Err("not asked".into()))))
            .with_cheap(Box::new(Tesseract));
        let root = [self.root.clone()];
        let out = &mut std::io::sink();
        self.engine
            .run_with(&root, &FolderSource, &Draw, &mut session, out)?;
        Ok(slice.facts())
    }
    /// The second look alone, as at the end of a run: what it asked for, and whether it is done.
    fn look(&mut self, slice: &Rc<Slice>, turn: bool) -> Result<(String, bool)> {
        self.engine.slice = Some(Rc::clone(slice));
        self.engine.photos = Met::default();
        let mut folders = [Folder {
            id: 1,
            path: self.root.as_os_str().as_encoded_bytes().to_vec(),
            seen: true,
            complete: true,
        }];
        let out = &mut std::io::sink();
        self.engine.walk(0, &mut folders[0], &FolderSource, out)?;
        self.engine.commit(out)?;
        let asked = Asked::default();
        let own = Rc::clone(&asked);
        let mut session = Session::new(Box::new(move || Ok(Ok(Own(Rc::clone(&own))))));
        let done = self.engine.read_photos_again(
            slice,
            &folders,
            &FolderSource,
            &Draw,
            &mut session,
            turn,
            out,
        )?;
        let asked = String::from_utf8_lossy(&asked.borrow()).into_owned();
        Ok((asked, done))
    }
    fn text(&self, name: &str) -> Result<String> {
        let place = self
            .engine
            .load_place(&model::place_key(1, name.as_bytes()))?;
        let served = place.served.ok_or_else(|| damage("not served"))?;
        let answer = stored_answer(self.engine.writer.reader(), &served.record)?;
        Ok(answer.text()?.trim_end().to_owned())
    }
    fn waiting(&mut self) -> Result<u64> {
        let slice = slice(LONG, false, &[])?;
        self.look(&slice, false)?;
        Ok(slice.facts().waiting_photos)
    }
}

#[test]
fn photos_are_read_again_once_the_newest_first_and_scans_are_not() -> Result<()> {
    let files = [
        ("a.jpg", b'a'),
        ("scan.jpg", 255),
        ("n.jpg", WORDLESS),
        ("b.jpg", b'b'),
    ];
    let mut album = Album::new("once", &files)?;
    assert_eq!(album.text("a.jpg")?, "poor a");
    let first = slice(LONG, false, &[])?;
    assert_eq!(album.look(&first, true)?, ("bna".into(), true));
    assert_eq!((first.facts().waiting_photos, first.end()), (0, None));
    let texts = ["a.jpg", "b.jpg", "n.jpg", "scan.jpg"].map(|name| album.text(name));
    let texts: Vec<_> = texts.into_iter().collect::<Result<_>>()?;
    assert_eq!(texts, ["good a", "good b", "poor n", "poor \u{ff}"]);
    // Another run finds nothing to do, neither for the own reader nor for Tesseract.
    assert_eq!(album.look(&slice(LONG, false, &[])?, true)?.0, "");
    let facts = album.run()?;
    assert_eq!((facts.waiting_photos, facts.waiting_pages), (0, 0));
    assert!(!facts.did_work && facts.stopped.is_empty());
    assert_eq!(album.text("a.jpg")?, "good a");
    Ok(())
}

#[test]
fn pictures_first_met_while_reading_are_counted_before_the_scans_are_read() -> Result<()> {
    use crate::ahead::Class::{Photos, PicturePages, Pictures};
    let mut album = Album::new("ahead", &[("a.jpg", b'a'), ("b.jpg", b'b')])?;
    let root = album.root.clone();
    let nowhere = root.join("nowhere");
    album.engine.options.look = Some(crate::LookOptions {
        model: nowhere.clone(),
        runtime: nowhere.clone(),
        runner: nowhere,
        threads: 1,
    });
    let vectors = (
        jsr_meaning::MAKER.to_owned(),
        jsr_meaning::cut_version().to_owned(),
    );
    let all = jsr_meaning::Coverage {
        served: 2,
        ..Default::default()
    };
    album.engine.summary.meaning.insert(vectors, all);
    let mut counted = || {
        let told = Rc::new(RefCell::new(Vec::new()));
        let tell = Rc::clone(&told);
        let slice = slice(LONG, false, &[])?;
        slice.tell_ahead(None, move |note| {
            if note.stage == WorkStage::Recognition {
                let left = |class| note.counts[class as usize].left;
                tell.borrow_mut()
                    .push([left(PicturePages), left(Pictures), left(Photos)]);
            }
        });
        // Nothing here can look at pictures, which comes after the scans and ends the run.
        assert!(album.run_in(&slice).is_err());
        let first = told.borrow().first().copied();
        Result::Ok(first)
    };
    // All is read, no text waits for its meaning, and pictures are to be looked at from now on.
    assert_eq!(counted()?, Some([0, 2, 2]));
    for name in ["c.jpg", "d.jpg", "e.jpg"] {
        std::fs::write(root.join(name), [b"c", name.as_bytes()].concat())?;
    }
    // Five to look at, and all five to read more closely, the new ones after their turn.
    assert_eq!(counted()?, Some([3, 5, 5]));
    Ok(())
}

#[test]
fn photos_wait_until_everything_else_is_read() -> Result<()> {
    let mut album = Album::new("last", &[("a.jpg", b'a'), ("b.jpg", b'b')])?;
    let now = slice(LONG, false, &[])?;
    assert_eq!(album.look(&now, false)?, (String::new(), false));
    assert_eq!(now.facts().waiting_photos, 2);
    // Whether time is left for them another day, the clock says. What comes before them may be
    // unable to go on, and then run after run would have nothing to do.
    assert_eq!(now.end(), None);
    // Nor is one begun without the time for it, or on battery.
    let short = slice(20_000, false, &[])?;
    assert_eq!(album.look(&short, true)?, (String::new(), false));
    let light = slice(LONG, true, &[])?;
    assert_eq!(album.look(&light, true)?, (String::new(), true));
    assert_eq!(album.text("b.jpg")?, "poor b");
    assert_eq!(album.waiting()?, 2);
    Ok(())
}

#[test]
fn photos_wait_for_nothing_in_languages_the_own_reader_cannot_write() -> Result<()> {
    let mut album = Album::new("languages", &[("a.jpg", b'a')])?;
    album.engine.wanted_languages = vec!["ell".into()];
    assert_eq!(
        album.look(&slice(LONG, false, &[])?, true)?,
        (String::new(), true)
    );
    assert_eq!(album.waiting()?, 0);
    album.engine.wanted_languages = vec!["eng".into()];
    album.engine.options.language = Some("eng+vie".into());
    assert_eq!(
        album.look(&slice(LONG, false, &[])?, true)?,
        (String::new(), true)
    );
    album.engine.options.language = Some("eng".into());
    assert_eq!(
        album.look(&slice(LONG, false, &[])?, true)?,
        ("a".into(), true)
    );
    // No language waits because the own reader's name of a text names none.
    album.engine.wanted_languages = vec!["eng".into()];
    assert_eq!(album.engine.language_wait(), (0, Vec::new()));
    Ok(())
}

#[test]
fn a_photo_the_own_reader_fails_on_is_given_up() -> Result<()> {
    // It ends the reader, or runs out of time.
    for (photo, tries) in [(FATAL, 2), (SLOW, 3)] {
        let files = [("a.jpg", b'a'), ("f.jpg", photo)];
        let mut album = Album::new(&format!("fails{photo}"), &files)?;
        let its = String::from(photo as char);
        let first = slice(LONG, false, &[])?;
        assert_eq!(album.look(&first, true)?, (format!("{its}a"), false));
        assert_eq!(
            (first.facts().waiting_photos, first.facts().stopped.len()),
            (1, 0)
        );
        for _ in 1..tries {
            assert_eq!(album.look(&slice(LONG, false, &[])?, true)?.0, its);
        }
        assert_eq!(
            album.look(&slice(LONG, false, &[])?, true)?,
            (String::new(), true)
        );
        assert_eq!(album.text("f.jpg")?, format!("poor {its}"));
    }
    Ok(())
}

#[test]
fn slow_photos_alone_are_given_up_too() -> Result<()> {
    let names = ["1.jpg", "2.jpg", "3.jpg", "4.jpg"];
    let mut album = Album::new("slow", &names.map(|name| (name, SLOW)))?;
    let mut asked = 0;
    for _ in 0..6 {
        let now = slice(LONG, false, &[])?;
        asked += album.look(&now, true)?.0.len();
    }
    // Three times each, and no more than three without one that works in a run.
    assert_eq!((asked, album.waiting()?), (12, 0));
    // Then nothing is said to have stopped any more; a run that only looks leaves what is said.
    for (light, left) in [(true, 1), (false, 0)] {
        let now = slice(LONG, light, &[("recognition time-out limit", 2)])?;
        assert!(album.look(&now, true)?.1);
        assert_eq!(now.facts().stopped.len(), left);
    }
    Ok(())
}

#[test]
fn a_broken_own_reader_stops_the_stage_and_no_photo_is_blamed() -> Result<()> {
    let names = ["1.jpg", "2.jpg", "3.jpg", "4.jpg"];
    let mut files = vec![("a.jpg", b'a')];
    files.extend(names.map(|name| (name, FATAL)));
    let mut album = Album::new("broken", &files)?;
    for _ in 0..4 {
        let slice = slice(LONG, false, &[])?;
        assert_eq!(album.look(&slice, true)?, ("fff".into(), true));
        let facts = slice.facts();
        assert_eq!(facts.stopped[&WorkStage::Photos], "recognition runner died");
        assert_eq!(facts.waiting_photos, 5, "none of them is to blame");
    }
    // The run after a stop begins with another one.
    let next = slice(LONG, false, &[("recognition runner died", 1)])?;
    assert_eq!(album.look(&next, true)?.0, "fafff");
    assert_eq!(album.text("a.jpg")?, "good a");
    // Stopped for it in run after run, they are given up: nothing is tried for ever.
    let mut runs = 0;
    while album.waiting()? > 0 {
        runs += 1;
        assert!(runs < 9);
        album.look(
            &slice(LONG, false, &[("recognition runner died", 3)])?,
            true,
        )?;
    }
    Ok(())
}

#[test]
fn a_run_without_the_models_says_so_and_keeps_every_text() -> Result<()> {
    let mut album = Album::new("models", &[("a.jpg", b'a')])?;
    let facts = album.run()?;
    assert_eq!(facts.waiting_photos, 1);
    assert!(facts.stopped[&WorkStage::Photos].contains("runtime"));
    assert_eq!(album.text("a.jpg")?, "poor a");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_scan_out_of_reach_holds_no_photo_back() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut album = Album::new("away", &[("a.jpg", b'a')])?;
    let away = album.root.join("away");
    std::fs::create_dir(&away)?;
    std::fs::write(away.join("scan.jpg"), [255, 1])?;
    // A light run lists the scan and reads no page of it. Then its folder can't be opened.
    album.run_in(&slice(LONG, true, &[])?)?;
    assert_eq!(album.engine.summary.recognition.waiting, 1);
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o000))?;
    let now = slice(LONG, false, &[])?;
    let facts = album.run_in(&now);
    std::fs::set_permissions(&away, std::fs::Permissions::from_mode(0o700))?;
    let facts = facts?;
    assert_eq!(facts.waiting_photos, 1);
    // The photo had its turn, which ends here for want of the reader's program.
    assert!(facts.stopped.contains_key(&WorkStage::Photos));
    assert_eq!(now.end(), None, "no run after this one has more to do");
    Ok(())
}
