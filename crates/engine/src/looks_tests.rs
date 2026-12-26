use super::*;
use jsr_store::memory::MemoryDisk;

/// Pictures whose file is there; what a place's file holds plays no part here.
struct Folderful;
impl Source for Folderful {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>>>> {
        Ok(Box::new(std::iter::empty()))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
        if path == b"gone.jpg" {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        Ok(Input::File(File::open(std::env::current_exe()?)?))
    }
}

/// Answers by the first byte of a content: 0 broken, 1 narrow, 2 changed; the model fails on 9.
#[derive(Default)]
struct Seen {
    asked: Vec<u8>,
    all_fail: bool,
    /// Something else ends the program once, while it looks at this one.
    ended_on: Option<u8>,
    at_once: usize,
}
impl Eyes for Seen {
    fn pixels(&mut self, _: File, content: Content) -> Result<Shown> {
        Ok(match content[0] {
            0 => Shown::Nothing("failed"),
            1 => Shown::Pixels(400, 20, vec![0; 24_000]),
            2 => Shown::Changed,
            n => Shown::Pixels(64, 64, vec![n; 12_288]),
        })
    }
    fn film(&mut self, _: File) -> Result<std::result::Result<f64, String>> {
        Ok(Err("no film here".into()))
    }
    fn frame(&mut self, _: u32) -> Result<Shown> {
        Ok(Shown::Changed)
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
            self.asked.push(rgb[0]);
            if self.all_fail || rgb[0] == 9 || self.ended_on.take_if(|n| *n == rgb[0]).is_some() {
                return Err(Failure::Broken("ended".into()));
            }
            let mut row = [0.0; jsr_look::DIMENSIONS];
            row[usize::from(rgb[0])] = 1.0;
            rows.push(row);
        }
        Ok(rows)
    }
}

fn folder() -> Folder {
    Folder {
        id: 1,
        path: b"/pictures".to_vec(),
        seen: true,
        complete: true,
    }
}

fn engine() -> Result<Engine> {
    let nowhere = PathBuf::from("/nowhere");
    let options = Options {
        look: Some(LookOptions {
            model: nowhere.clone(),
            runtime: nowhere.clone(),
            runner: nowhere,
            threads: 1,
        }),
        ..Options::default()
    };
    Engine::on_disk(Arc::new(MemoryDisk::new()), options)
}

fn slice(engine: &mut Engine, light: bool, ms: u64) -> Result<Rc<Slice>> {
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
    engine.slice = Some(slice.clone());
    Ok(slice)
}

/// The walk meets a picture with this content.
fn meet(engine: &mut Engine, name: &str, content: u8, mtime: i128, kind: &str) -> Result<()> {
    let mut place = Place {
        reader_record: Vec::new(),
        recognition: Default::default(),
        size: 12,
        mtime,
        kind: kind.into(),
        outcome: "no-text".into(),
        seen: true,
        again: false,
        tries: 0,
        deaths: 0,
        attempt: String::new(),
        attempted_fingerprint: vec![content; 32],
        served: None,
        waiting_since: 0,
    };
    decide::whole_version(&mut place, vec![content; 32], Vec::new(), [0; 2])?;
    engine.meet_picture(&model::place_key(1, name.as_bytes()), &place);
    Ok(())
}

fn look(engine: &mut Engine, slice: &Slice, eyes: &mut Seen) -> Result<(bool, u64)> {
    let mut out = std::io::sink();
    let done = engine.look_at_pictures(slice, &[folder()], &Folderful, Some(eyes), &mut out)?;
    Ok((done, slice.facts().waiting_looks))
}

const LONG: u64 = 900_000;

#[test]
fn every_picture_is_looked_at_once_the_newest_first() -> Result<()> {
    let mut engine = engine()?;
    for pass in 0..2 {
        let slice = slice(&mut engine, false, LONG)?;
        for (name, content, mtime, kind) in [
            ("old.jpg", 5, 1, "picture"),
            ("new.jpg", 6, 9, "picture"),
            // The same content twice, and a file that is no picture.
            ("copy.jpg", 5, 3, "picture"),
            ("middle.jpg", 7, 5, "picture"),
            ("letter.pdf", 8, 20, "pdf"),
        ] {
            meet(&mut engine, name, content, mtime, kind)?;
        }
        let mut eyes = Seen::default();
        assert_eq!(look(&mut engine, &slice, &mut eyes)?, (true, 0));
        assert_eq!(eyes.asked, if pass == 0 { vec![6, 7, 5] } else { vec![] });
    }
    let key = Look::key([6; 32], 1, jsr_look::MAKER).map_err(|e| damage(e.0))?;
    let bytes = engine.writer.reader().record(&key)?.unwrap_or_default();
    let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&key))?;
    let mut expected = [0; jsr_look::DIMENSIONS];
    expected[6] = 127;
    assert_eq!(
        record.look().map_err(|e| damage(e.0))?,
        Some(Look::Values(&expected))
    );
    Ok(())
}

#[test]
fn a_picture_that_shows_nothing_is_settled_and_a_changed_one_waits_for_its_reading() -> Result<()> {
    let mut engine = engine()?;
    let slice = slice(&mut engine, false, LONG)?;
    for (name, content) in [("a", 0), ("b", 1), ("c", 2), ("gone.jpg", 6)] {
        meet(&mut engine, name, content, 1, "picture")?;
    }
    let mut eyes = Seen::default();
    assert_eq!(look(&mut engine, &slice, &mut eyes)?, (true, 0));
    assert!(eyes.asked.is_empty());
    for (content, kept) in [(0, true), (1, true), (2, false), (6, false)] {
        assert_eq!(engine.has_look([content; 32], 1)?, kept, "{content}");
    }
    Ok(())
}

#[test]
fn a_light_run_only_counts_and_a_short_slice_begins_nothing() -> Result<()> {
    let mut engine = engine()?;
    // The third of the last one is too short.
    for (light, ms, done) in [
        (true, LONG, true),
        (false, 5_000, false),
        (false, 20_000, false),
    ] {
        let slice = slice(&mut engine, light, ms)?;
        meet(&mut engine, "a", 5, 1, "picture")?;
        let mut eyes = Seen::default();
        assert_eq!(look(&mut engine, &slice, &mut eyes)?, (done, 1));
        assert_eq!(slice.end().is_none(), done, "another run follows soon");
        assert!(eyes.asked.is_empty());
    }
    Ok(())
}

#[test]
fn one_picture_the_model_fails_on_does_not_stop_the_others() -> Result<()> {
    for (at_once, asked) in [(1, vec![9, 5, 9, 6, 7]), (3, vec![9, 9, 5, 6, 9, 7])] {
        let mut engine = engine()?;
        let slice = slice(&mut engine, false, LONG)?;
        for (name, content, mtime) in [("bad", 9, 4), ("a", 5, 3), ("b", 6, 2), ("c", 7, 1)] {
            meet(&mut engine, name, content, mtime, "picture")?;
        }
        let mut eyes = Seen {
            at_once,
            ..Seen::default()
        };
        assert_eq!(look(&mut engine, &slice, &mut eyes)?, (true, 0));
        assert_eq!(eyes.asked, asked);
        for content in [5, 6, 7, 9] {
            assert!(engine.has_look([content; 32], 1)?, "not tried in every run");
        }
        assert!(slice.facts().stopped.is_empty());
    }
    Ok(())
}

#[test]
fn a_program_ended_once_costs_no_picture_its_look() -> Result<()> {
    let mut engine = engine()?;
    let slice = slice(&mut engine, false, LONG)?;
    for (name, content, mtime) in [("a", 5, 3), ("b", 6, 2), ("c", 7, 1)] {
        meet(&mut engine, name, content, mtime, "picture")?;
    }
    let mut eyes = Seen {
        ended_on: Some(5),
        ..Seen::default()
    };
    assert_eq!(look(&mut engine, &slice, &mut eyes)?, (true, 0));
    assert_eq!(eyes.asked, [5, 6, 5, 7]);
    let key = Look::key([5; 32], 1, jsr_look::MAKER).map_err(|e| damage(e.0))?;
    let bytes = engine.writer.reader().record(&key)?.unwrap_or_default();
    let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&key))?;
    let look = record.look().map_err(|e| damage(e.0))?;
    assert!(matches!(look, Some(Look::Values(_))), "{look:?}");
    Ok(())
}

#[test]
fn a_model_that_only_fails_stops_the_stage_and_blames_no_picture() -> Result<()> {
    let mut engine = engine()?;
    let slice = slice(&mut engine, false, LONG)?;
    for content in 10..20 {
        meet(&mut engine, &format!("{content}"), content, 1, "picture")?;
    }
    let mut eyes = Seen {
        all_fail: true,
        ..Seen::default()
    };
    assert_eq!(look(&mut engine, &slice, &mut eyes)?, (true, 10));
    assert_eq!(eyes.asked.len(), FAILURES);
    assert!(!engine.has_look([10; 32], 1)?);
    assert!(slice.facts().stopped[&WorkStage::Looks].contains("ended"));
    Ok(())
}

/// A photo no program here opens is asked for again by a later run; one that breaks is not.
#[test]
fn a_photo_without_a_program_for_it_is_not_settled() {
    assert_eq!(
        without(&Refused::NoReader("no /usr/bin/magick".into())),
        Shown::Changed
    );
    assert_eq!(without(&Refused::Died), Shown::Nothing("drawing died"));
}

#[cfg(test)]
mod films_tests;
