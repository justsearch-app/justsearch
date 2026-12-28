use super::*;
use jsr_store::memory::MemoryDisk;

/// Recordings are small text files here: the first byte says what is heard.
const TALK: u8 = b't';
const MUSIC: u8 = b'm';
const SILENCE: u8 = b's';
const DAMAGED: u8 = b'd';
const NO_DECODER: u8 = b'n';
/// The model program fails on this one.
const FATAL: u8 = b'f';

/// Answers for the decoder and the model: `<what><minutes>`, for example `t12`.
#[derive(Default)]
struct Told {
    now: (u8, u32),
    minute: u32,
    opened: usize,
    asked: Vec<(u8, u32)>,
    all_fail: bool,
    /// The model program is ended from outside once, on this one.
    ended_on: Option<u8>,
    /// The slice, and what the stage had left of it at the last minute asked for.
    slice: Option<(Rc<Slice>, Duration)>,
    /// The time is up after so many minutes.
    most: Option<usize>,
}

impl Ears for Told {
    fn open(&mut self, mut file: File) -> std::result::Result<(), Piece> {
        let mut text = String::new();
        std::io::Seek::rewind(&mut file).unwrap();
        file.read_to_string(&mut text).unwrap();
        self.now = (text.as_bytes()[0], text[1..3].parse().unwrap());
        self.opened += 1;
        match self.now.0 {
            NO_DECODER => Err(Piece::Unknown("no decoder".into())),
            _ => Ok(()),
        }
    }
    fn minute(&mut self, minute: u32, _: &dyn Fn() -> bool) -> Piece {
        self.minute = minute;
        if let Some((slice, left)) = &mut self.slice {
            *left = slice.stage_left();
        }
        if self.most.is_some_and(|most| self.asked.len() >= most) {
            return Piece::Stopped;
        }
        match self.now {
            (DAMAGED, _) => Piece::Broken("damaged".into()),
            (_, minutes) if minute >= minutes => Piece::Samples(Vec::new()),
            (SILENCE, _) => Piece::Samples(vec![0; 16_000]),
            _ => Piece::Samples([500, -500].repeat(8_000)),
        }
    }
    fn words(&mut self, _: &[i16], _: Instant) -> std::result::Result<Vec<Word>, Failure> {
        self.asked.push((self.now.0, self.minute));
        let ended = self.ended_on.take_if(|n| *n == self.now.0).is_some();
        if self.all_fail || self.now.0 == FATAL || ended {
            return Err(Failure::Broken("ended".into()));
        }
        let said = match self.now.0 {
            MUSIC => "Il.".to_owned(),
            what => format!("{} says number{} here", what as char, self.minute),
        };
        let words = said.split(' ').enumerate();
        Ok(words
            .map(|(n, text)| Word {
                start: n as u32 * 6_000,
                text: text.into(),
            })
            .collect())
    }
}

struct Shelf {
    root: PathBuf,
    folder: Folder,
    engine: Engine,
}

impl Shelf {
    fn new(name: &str) -> Result<Self> {
        let root = std::env::temp_dir().join(format!("jsr-hear-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        // A walk takes a folder only by its real path.
        let root = root.canonicalize()?;
        let nowhere = PathBuf::from("/nowhere");
        let options = Options {
            listen: Some(ListenOptions {
                model: nowhere.clone(),
                runtime: nowhere.clone(),
                runner: nowhere,
                threads: 1,
            }),
            ..Options::default()
        };
        Ok(Self {
            folder: Folder {
                id: 1,
                path: root.as_os_str().as_encoded_bytes().to_vec(),
                seen: true,
                complete: true,
            },
            root,
            engine: Engine::on_disk(Arc::new(MemoryDisk::new()), options)?,
        })
    }

    /// `seconds` is when the file was made.
    fn put(&self, name: &str, text: &str, seconds: u64) -> Result<()> {
        let path = self.root.join(name);
        std::fs::write(&path, text)?;
        let time = UNIX_EPOCH + Duration::from_secs(1_000_000_000 + seconds);
        Ok(File::options().write(true).open(path)?.set_modified(time)?)
    }

    fn walk(&mut self, light: bool, ms: u64) -> Result<Rc<Slice>> {
        let bounds = crate::RunBounds {
            slice_ms: ms,
            ..Default::default()
        };
        let slice = Slice::new(
            bounds,
            light,
            1,
            Instant::now(),
            BTreeMap::new(),
            || false,
            |_| Ok(()),
        )?;
        self.engine.slice = Some(slice.clone());
        self.engine.sounds = Met::default();
        let mut folder = self.folder.clone();
        let out = &mut std::io::sink();
        self.engine.walk(0, &mut folder, &FolderSource, out)?;
        self.engine.commit(out)?;
        Ok(slice)
    }

    /// As if these were last checked fifteen days ago.
    fn checked_long_ago(&mut self, names: &[&str]) -> Result<()> {
        let at = slice_work::check_time() - 15 * 86_400_000;
        for name in names {
            let key = model::place_key(1, name.as_bytes());
            self.engine.set_last_check(&key, at)?;
        }
        Ok(())
    }

    fn run(&mut self, ears: &mut Told) -> Result<crate::RunFacts> {
        let slice = self.walk(false, 900_000)?;
        let folders = [self.folder.clone()];
        let out = &mut std::io::sink();
        self.engine
            .listen_to_recordings(&slice, &folders, &FolderSource, Some(ears), out)?;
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

#[test]
fn every_recording_is_heard_once_the_newest_first_wherever_it_lies() -> Result<()> {
    let mut shelf = Shelf::new("once")?;
    shelf.put("early.mp3", "t01 old", 1)?;
    shelf.put("new.ogg", "a02 new", 9)?;
    shelf.put("notes.xyz", "t01 no recording", 20)?;
    let mut ears = Told::default();
    assert_eq!(shelf.run(&mut ears)?.waiting_sounds, 0);
    assert_eq!(ears.asked, [(b'a', 0), (b'a', 1), (TALK, 0)]);
    assert_eq!(
        shelf.part("new.ogg", "text")?,
        "a says number0\nhere\n\na says number1\nhere"
    );
    assert_eq!(shelf.part("new.ogg", "marks")?, "0 page 1\n21 page 2\n");
    assert_eq!(shelf.place("new.ogg")?.outcome, "full");
    assert_eq!(shelf.place("notes.xyz")?.kind, "unread-kind");

    // Copied, moved and touched: the same sound needs no listening, and it goes first.
    shelf.put("copy.wav", "a02 new", 3)?;
    shelf.put("other.mp3", "t01 other", 30)?;
    std::fs::rename(shelf.root.join("early.mp3"), shelf.root.join("moved.mp3"))?;
    shelf.put("new.ogg", "a02 new", 12)?;
    let mut ears = Told {
        most: Some(0),
        ..Told::default()
    };
    assert_eq!(shelf.run(&mut ears)?.waiting_sounds, 1);
    assert_eq!((ears.opened, ears.asked.len()), (1, 0));
    for name in ["copy.wav", "moved.mp3", "new.ogg"] {
        assert_eq!(shelf.place(name)?.outcome, "full", "{name}");
    }
    let mut ears = Told::default();
    assert_eq!(shelf.run(&mut ears)?.waiting_sounds, 0);
    assert_eq!(ears.asked, [(TALK, 0)], "only the one not heard yet");
    let mut ears = Told::default();
    shelf.run(&mut ears)?;
    assert_eq!(ears.opened, 0);
    // Nor does any of them count as waiting.
    shelf.walk(true, 900_000)?;
    assert!(shelf.engine.sounds.waiting.is_empty());
    Ok(())
}

#[test]
fn a_run_that_ends_in_the_middle_of_a_recording_loses_no_minute() -> Result<()> {
    let mut shelf = Shelf::new("middle")?;
    shelf.put("long.mp3", "t31", 1)?;
    let mut ears = Told {
        most: Some(3),
        ..Told::default()
    };
    assert_eq!(shelf.run(&mut ears)?.waiting_sounds, 1);
    assert_eq!(shelf.place("long.mp3")?.kind, "unread-kind");
    let mut later = Told::default();
    assert_eq!(shelf.run(&mut later)?.waiting_sounds, 0);
    let minutes = |ears: &Told| ears.asked.iter().map(|(_, m)| *m).collect::<Vec<_>>();
    assert_eq!(minutes(&ears), [0, 5, 10]);
    assert_eq!(minutes(&later), [15, 20, 25, 30]);
    // What was not heard is said.
    assert_eq!(shelf.place("long.mp3")?.outcome, "cut sound-minutes");
    let text = shelf.part("long.mp3", "text")?;
    assert!(text.contains("number25") && !text.contains("number24"));
    assert!(shelf.part("long.mp3", "marks")?.contains(" page 26\n"));
    // Each word of its text has its time, in the minute it stands in.
    let content = Sha256::digest(b"t31").into();
    let times = heard_times(shelf.engine.writer.reader(), content)?;
    assert_eq!(times.len(), 7);
    assert_eq!(times[1], (5, vec![0, 6_000, 12_000, 18_000]));
    let words = times.iter().map(|(_, all)| all.len()).sum::<usize>();
    assert_eq!(words, text.split_whitespace().count());
    Ok(())
}

#[test]
fn nothing_is_written_for_silence_music_or_a_damaged_file() -> Result<()> {
    let mut shelf = Shelf::new("nothing")?;
    for (name, text) in [("s.wav", "s02"), ("m.mp3", "m02"), ("d.flac", "d01")] {
        shelf.put(name, text, 1)?;
    }
    for pass in 0..2 {
        let mut ears = Told::default();
        assert_eq!(shelf.run(&mut ears)?.waiting_sounds, 0);
        // Silence never reaches the model, and nothing is tried again.
        let asked = [(MUSIC, 0), (MUSIC, 1)];
        assert_eq!(ears.asked, if pass == 0 { &asked[..] } else { &[] });
    }
    for (name, outcome) in [
        ("s.wav", "no-text"),
        ("m.mp3", "no-text"),
        ("d.flac", "failed damaged"),
    ] {
        assert_eq!(shelf.place(name)?.outcome, outcome);
        assert_eq!(shelf.part(name, "text")?, "");
    }
    Ok(())
}

#[test]
fn a_changed_recording_is_a_name_again_until_it_is_heard() -> Result<()> {
    let mut shelf = Shelf::new("changed")?;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.run(&mut Told::default())?;
    // Without the model the words stay as long as the file does.
    let model = shelf.engine.options.listen.take();
    shelf.walk(false, 900_000)?;
    assert_eq!(shelf.place("a.mp3")?.outcome, "full");
    assert!(shelf.engine.sounds.waiting.is_empty());
    shelf.put("a.mp3", "b01", 2)?;
    shelf.walk(false, 900_000)?;
    let place = shelf.place("a.mp3")?;
    assert_eq!((place.kind.as_str(), place.served), ("unread-kind", None));
    shelf.engine.options.listen = model;
    shelf.run(&mut Told::default())?;
    assert!(shelf.part("a.mp3", "text")?.starts_with("b says"));
    // A later model hears it again; until then the words stay.
    let key = model::place_key(1, b"a.mp3");
    let old = shelf.place("a.mp3")?;
    let mut earlier = old.clone();
    earlier.attempt = "sound 0;earlier".into();
    shelf
        .engine
        .put(&key, Some(&old), Some(&earlier), None, None)?;
    shelf.engine.commit(&mut std::io::sink())?;
    shelf.walk(false, 900_000)?;
    assert_eq!(shelf.engine.sounds.waiting.len(), 1);
    assert_eq!(shelf.place("a.mp3")?.outcome, "full");
    Ok(())
}

/// The folder, noting what is opened.
#[derive(Default)]
struct Reads(std::cell::RefCell<Vec<Vec<u8>>>);
impl Source for Reads {
    fn events(
        &self,
        folder: &Folder,
        options: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        FolderSource.events(folder, options)
    }
    fn open(&self, folder: &Folder, path: &[u8]) -> std::io::Result<Input> {
        self.0.borrow_mut().push(path.to_vec());
        FolderSource.open(folder, path)
    }
}

/// Nobody took the words away: whoever renames a recording finds it at once, on battery and with
/// speech search turned off.
#[test]
fn a_moved_or_touched_recording_keeps_its_words_in_every_run() -> Result<()> {
    let mut shelf = Shelf::new("kept")?;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.put("b.mp3", "b01", 1)?;
    shelf.run(&mut Told::default())?;
    shelf.put("other.mp3", "c01 of its own size", 5)?;
    let model = shelf.engine.options.listen.clone();
    let mut now = ("a.mp3".to_owned(), 1);
    for (light, on) in [(true, true), (true, false), (false, false)] {
        let next = format!("moved {light} {on}.mp3");
        std::fs::rename(shelf.root.join(&now.0), shelf.root.join(&next))?;
        now = (next, now.1 + 1);
        shelf.put("b.mp3", "b01", now.1)?;
        shelf.put("same size.mp3", "c01", 50)?;
        shelf.engine.options.listen = model.clone().filter(|_| on);
        let slice = shelf.walk(light, 900_000)?;
        let out = &mut std::io::sink();
        let folders = [shelf.folder.clone()];
        let reads = Reads::default();
        shelf.engine.return_sounds(&slice, &folders, &reads, out)?;
        assert_eq!(
            reads.0.take().len(),
            2,
            "no other is read, of whatever size"
        );
        let done = shelf
            .engine
            .listen_to_recordings(&slice, &folders, &FolderSource, None, out)?;
        assert!(done);
        for name in [&*now.0, "b.mp3"] {
            assert_eq!(shelf.place(name)?.outcome, "full", "{name} {light} {on}");
        }
        assert!(shelf.part("b.mp3", "text")?.starts_with("b says"));
        assert_eq!(shelf.place("other.mp3")?.kind, "unread-kind");
        assert_eq!(slice.facts().waiting_sounds, 2 * u64::from(on));
    }
    Ok(())
}

/// The run that saw it go was ended before it looked for the words: by its time, or killed.
#[test]
fn a_run_that_is_cut_takes_no_words_of_a_moved_recording_away() -> Result<()> {
    let mut shelf = Shelf::new("cut")?;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.put("b.mp3", "b01", 1)?;
    shelf.run(&mut Told::default())?;
    shelf.engine.options.listen = None;
    std::fs::rename(shelf.root.join("a.mp3"), shelf.root.join("moved.mp3"))?;
    shelf.put("b.mp3", "b01", 2)?;
    let folders = [shelf.folder.clone()];
    let out = &mut std::io::sink();
    let cut = shelf.walk(false, 900_000)?;
    cut.test_expire();
    shelf
        .engine
        .return_sounds(&cut, &folders, &FolderSource, out)?;
    assert_eq!(shelf.place("moved.mp3")?.kind, "unread-kind");
    shelf.walk(true, 900_000)?;
    let slice = shelf.walk(true, 900_000)?;
    shelf
        .engine
        .return_sounds(&slice, &folders, &FolderSource, out)?;
    assert!(shelf.part("moved.mp3", "text")?.starts_with("t says"));
    assert!(shelf.part("b.mp3", "text")?.starts_with("b says"));
    assert!(shelf.engine.left_sounds()?.is_empty());
    Ok(())
}

/// Two recordings of one size and time swap their names: only their content tells. The regular
/// check of contents sees it, also with speech search turned off.
#[test]
fn the_check_of_contents_puts_swapped_recordings_right() -> Result<()> {
    let mut shelf = Shelf::new("swapped")?;
    shelf.engine.personal_form = true;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.put("b.mp3", "b01", 1)?;
    shelf.run(&mut Told::default())?;
    let model = shelf.engine.options.listen.take();
    let folders = [shelf.folder.clone()];
    let out = &mut std::io::sink();
    let mut check = |shelf: &mut Shelf| -> Result<()> {
        shelf.checked_long_ago(&["a.mp3", "b.mp3"])?;
        let slice = shelf.walk(false, 900_000)?;
        shelf.engine.unchanged_count = 100_000;
        shelf
            .engine
            .fingerprint_in_turn(&folders, &FolderSource, 0, out)?;
        shelf
            .engine
            .return_sounds(&slice, &folders, &FolderSource, out)
    };
    let swap = |shelf: &Shelf| -> Result<()> {
        let at = |name| shelf.root.join(name);
        std::fs::rename(at("a.mp3"), at("c"))?;
        std::fs::rename(at("b.mp3"), at("a.mp3"))?;
        Ok(std::fs::rename(at("c"), at("b.mp3"))?)
    };
    swap(&shelf)?;
    check(&mut shelf)?;
    assert!(shelf.part("a.mp3", "text")?.starts_with("b says"));
    assert!(shelf.part("b.mp3", "text")?.starts_with("t says"));
    // One never heard is a name until it is.
    shelf.put("a.mp3", "x01", 1)?;
    check(&mut shelf)?;
    assert_eq!(shelf.place("a.mp3")?.kind, "unread-kind");
    shelf.engine.options.listen = model;
    shelf.run(&mut Told::default())?;
    assert!(shelf.part("a.mp3", "text")?.starts_with("x says"));
    Ok(())
}

/// A run looks at one file's content at least. In a small collection that would be the same
/// recordings again in every run.
#[test]
fn a_recording_has_its_turn_after_a_whole_period_and_in_a_full_run() -> Result<()> {
    let mut shelf = Shelf::new("period")?;
    shelf.engine.personal_form = true;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.run(&mut Told::default())?;
    let folders = [shelf.folder.clone()];
    let read = |shelf: &mut Shelf, light| -> Result<u64> {
        shelf.walk(light, 900_000)?;
        shelf.engine.unchanged_count = 1;
        let before = shelf.engine.rechecked;
        let out = &mut std::io::sink();
        shelf
            .engine
            .fingerprint_in_turn(&folders, &FolderSource, 0, out)?;
        Ok(shelf.engine.rechecked - before)
    };
    assert_eq!(read(&mut shelf, false)?, 0);
    shelf.checked_long_ago(&["a.mp3"])?;
    assert_eq!(read(&mut shelf, true)?, 0);
    assert_eq!(read(&mut shelf, false)?, 1);
    assert_eq!(read(&mut shelf, false)?, 0);
    Ok(())
}

#[test]
fn recordings_heard_get_a_turn_in_the_check_of_contents_at_once() -> Result<()> {
    let mut shelf = Shelf::new("first turn")?;
    shelf.engine.personal_form = true;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.run(&mut Told::default())?;
    let key = model::place_key(1, b"a.mp3");
    assert!(Engine::last_check(shelf.engine.writer.reader(), &key)?.is_some());
    Ok(())
}

/// Recordings settled by an earlier program had no turn in that check.
#[test]
fn recordings_heard_before_get_their_turn_in_the_check_of_contents() -> Result<()> {
    let mut shelf = Shelf::new("turn")?;
    shelf.engine.personal_form = true;
    shelf.put("a.mp3", "t01", 1)?;
    shelf.run(&mut Told::default())?;
    let key = model::place_key(1, b"a.mp3");
    let turn = |shelf: &Shelf| Engine::last_check(shelf.engine.writer.reader(), &key);
    shelf.engine.clear_last_check(&key)?;
    shelf.engine.dirty = true;
    shelf.engine.commit(&mut std::io::sink())?;
    assert_eq!(turn(&shelf)?, None);
    shelf.walk(true, 900_000)?;
    let given = turn(&shelf)?;
    assert!(given.is_some());
    shelf.walk(true, 900_000)?;
    assert_eq!(turn(&shelf)?, given, "once");
    // What is a name again has none.
    shelf.put("a.mp3", "b01", 2)?;
    shelf.walk(true, 900_000)?;
    assert_eq!(turn(&shelf)?, None);
    Ok(())
}

#[test]
fn a_light_run_only_counts_and_a_short_slice_begins_nothing() -> Result<()> {
    let mut shelf = Shelf::new("light")?;
    shelf.put("a.mp3", "t01", 1)?;
    for (light, ms) in [(true, 900_000), (false, 9_000)] {
        let slice = shelf.walk(light, ms)?;
        let mut ears = Told::default();
        let done = shelf.engine.listen_to_recordings(
            &slice,
            &[shelf.folder.clone()],
            &FolderSource,
            Some(&mut ears),
            &mut std::io::sink(),
        )?;
        assert_eq!((ears.opened, slice.facts().waiting_sounds), (0, 1));
        assert_eq!(
            (done, slice.end().is_none()),
            (light, light),
            "another run follows soon"
        );
    }
    Ok(())
}

/// A third of the slice, however much of it is left.
#[test]
fn listening_takes_a_third_of_a_slice() -> Result<()> {
    let mut shelf = Shelf::new("third")?;
    shelf.put("a.mp3", "t01", 1)?;
    let slice = shelf.walk(false, 900_000)?;
    assert!(slice.stage_left() > Duration::from_secs(600));
    let mut ears = Told {
        slice: Some((slice.clone(), Duration::MAX)),
        ..Told::default()
    };
    shelf.engine.listen_to_recordings(
        &slice,
        &[shelf.folder.clone()],
        &FolderSource,
        Some(&mut ears),
        &mut std::io::sink(),
    )?;
    let left = ears.slice.map_or(Duration::MAX, |(_, left)| left);
    assert!(
        left <= Duration::from_secs(300) && left > Duration::from_secs(200),
        "{left:?}"
    );
    Ok(())
}

#[test]
fn a_recording_nothing_decodes_is_no_waiting_work_and_the_reason_is_told() -> Result<()> {
    let mut shelf = Shelf::new("waits")?;
    shelf.put("a.m4a", "n01", 9)?;
    shelf.put("b.wav", "t01", 1)?;
    let facts = shelf.run(&mut Told::default())?;
    assert_eq!(facts.waiting_sounds, 0);
    assert_eq!(facts.stopped[&WorkStage::Listening], "no decoder");
    assert_eq!(shelf.place("a.m4a")?.kind, "unread-kind");
    assert_eq!(shelf.place("b.wav")?.outcome, "full");
    // A decoder may have come since: every run asks again.
    let mut ears = Told::default();
    shelf.run(&mut ears)?;
    assert_eq!(ears.opened, 1);
    Ok(())
}

#[test]
fn a_model_that_fails_on_one_recording_hears_the_others_and_one_that_only_fails_stops() -> Result<()>
{
    let mut shelf = Shelf::new("fails")?;
    for (name, text, time) in [
        ("bad.mp3", "f01", 9),
        ("a.mp3", "a01", 2),
        ("b.mp3", "b01", 1),
    ] {
        shelf.put(name, text, time)?;
    }
    let mut ears = Told::default();
    let facts = shelf.run(&mut ears)?;
    assert_eq!((facts.waiting_sounds, facts.stopped.len()), (1, 0));
    assert_eq!(ears.asked, [(FATAL, 0), (FATAL, 0), (b'a', 0), (b'b', 0)]);
    // It took others, so this one is to blame and not tried again.
    let mut ears = Told::default();
    assert_eq!(shelf.run(&mut ears)?.waiting_sounds, 0);
    assert!(ears.asked.is_empty());
    assert_eq!(shelf.place("bad.mp3")?.outcome, "no-text");

    for n in 0..5 {
        shelf.put(&format!("{n}.mp3"), &format!("c01 {n}"), n)?;
    }
    let mut ears = Told {
        all_fail: true,
        ..Told::default()
    };
    let facts = shelf.run(&mut ears)?;
    assert_eq!((facts.waiting_sounds, ears.asked.len()), (5, 2 * FAILURES));
    assert!(facts.stopped[&WorkStage::Listening].contains("ended"));
    Ok(())
}

/// A run that is over before it heard anything knows no more than the one before.
#[test]
fn a_stop_is_remembered_until_a_recording_is_tried_again() -> Result<()> {
    let mut shelf = Shelf::new("untried")?;
    shelf.put("a.mp3", "a01", 1)?;
    // Then a long one, of which a run hears a part.
    let tries = [
        (1, None, 0, 1),
        (900_000, None, 1, 0),
        (900_000, Some(3), 3, 0),
    ];
    for (ms, most, asked, stopped) in tries {
        if most.is_some() {
            shelf.put("long.mp3", "t31", 2)?;
        }
        shelf.walk(false, 900_000)?;
        let bounds = crate::RunBounds {
            slice_ms: ms,
            ..Default::default()
        };
        let begun = Instant::now();
        let none = BTreeMap::new();
        let slice = Slice::new(bounds, false, 1, begun, none, || false, |_| Ok(()))?;
        slice.stopped_stage(WorkStage::Listening, "ended".into());
        let mut ears = Told {
            most,
            ..Told::default()
        };
        let folders = [shelf.folder.clone()];
        let out = &mut std::io::sink();
        let ear = Some(&mut ears as &mut dyn Ears);
        shelf
            .engine
            .listen_to_recordings(&slice, &folders, &FolderSource, ear, out)?;
        assert_eq!(
            (ears.asked.len(), slice.facts().stopped.len()),
            (asked, stopped)
        );
    }
    Ok(())
}

/// The system may end the program for want of memory: that says nothing of the recording.
#[test]
fn a_program_ended_once_costs_no_minute_its_words() -> Result<()> {
    let mut shelf = Shelf::new("ended")?;
    shelf.put("a.mp3", "a02", 2)?;
    shelf.put("b.mp3", "b01", 1)?;
    let mut ears = Told {
        ended_on: Some(b'a'),
        ..Told::default()
    };
    let facts = shelf.run(&mut ears)?;
    assert_eq!((facts.waiting_sounds, facts.stopped.len()), (0, 0));
    assert_eq!(ears.asked, [(b'a', 0), (b'a', 0), (b'a', 1), (b'b', 0)]);
    assert!(shelf.part("a.mp3", "text")?.contains("number0"));
    Ok(())
}
