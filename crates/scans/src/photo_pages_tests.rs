//! The second look at photographed pages (`photo_pages`).
use super::*;
use crate::{Looked, Route, photo_for, photo_key, photo_maker, photo_settled, second_look};
use std::time::Duration;

fn cheap() -> Options {
    Options {
        second: true,
        ..personal(Route::Cheap)
    }
}
fn look(mem: &mut Mem, drawer: &Script, mode: Mode, languages: &str) -> Result<Looked> {
    let session = session(mode, &mem.log);
    look_in(session, mem, drawer, languages)
}
fn look_in<R: Recognizer>(
    mut session: Session<R>,
    mem: &mut Mem,
    drawer: &Script,
    languages: &str,
) -> Result<Looked> {
    let (kind, reader, served, outcome, coverage) = (
        mem.kind.clone(),
        mem.reader.clone(),
        mem.served.clone(),
        mem.outcome.clone(),
        mem.coverage.clone(),
    );
    let place = Place {
        kind: &kind,
        reader: &reader,
        served: served.as_deref(),
        outcome: &outcome,
        coverage: &coverage,
    };
    let options = personal(Route::Heavy);
    let looked = second_look(mem, &place, &mut session, drawer, &options, languages)?;
    session.close()?;
    mem.commit().map_err(StageError::Ledger)?;
    Ok(looked)
}
/// A picture of this one gray, read by Tesseract. 2 is one it is unsure of.
fn read(gray: u8, log: &Log, options: &Options) -> Result<(Mem, Script)> {
    let mut mem = Mem::new("picture", &["1"], log);
    let drawer = Script::new(&[Draw::Pixels(gray, "")], log);
    run_routed(&mut mem, &drawer, Mode::Normal, options)?;
    log.borrow_mut().clear();
    Ok((mem, drawer))
}
fn work(log: &Log) -> usize {
    count(log, |e| {
        matches!(e, Event::Open | Event::Cheap(_) | Event::Recognize(_))
    })
}

#[test]
fn a_photographed_page_gets_the_own_readers_text_and_keeps_it() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = read(2, &log, &cheap())?;
    assert_eq!(mem.served_text(), "maybe a word\n");
    let before = mem.served.clone();
    let looked = look(&mut mem, &drawer, Mode::Normal, "eng")?;
    assert_eq!(looked, Looked::Better { read: true });
    assert_eq!(mem.served_text(), "word2\n");
    let saved = mem.served_bytes();
    assert!(check(&mem, &Record::read(&saved, saved.len(), None)?)?);
    let maker = mem.coverage.served.keys().next().unwrap().clone();
    assert_eq!(maker, photo_maker("eng"));
    assert_eq!((mem.coverage.recognized, mem.coverage.waiting), (1, 0));
    // The next runs with Tesseract take it as read.
    log.borrow_mut().clear();
    run_routed(&mut mem, &drawer, Mode::Normal, &cheap())?;
    assert_eq!((work(&log), mem.served_bytes()), (0, saved));
    // A copy of the file has Tesseract's text first, then this one without another reading.
    mem.served = before;
    assert_eq!(
        look(&mut mem, &drawer, Mode::Normal, "eng")?,
        Looked::Better { read: false }
    );
    assert_eq!((work(&log), mem.served_text().as_str()), (0, "word2\n"));
    Ok(())
}

/// Hundreds may wait, each for some seconds: a computer switched off meanwhile loses few.
#[test]
fn photos_are_saved_by_time() -> Result<()> {
    for (save_after, saved) in [(Duration::ZERO, 2), (Duration::from_secs(3600), 1)] {
        let log = Log::default();
        let (mut mem, drawer) = read(2, &log, &cheap())?;
        let mut session = session(Mode::Normal, &log);
        session.save_after = save_after;
        look_in(session, &mut mem, &drawer, "eng")?;
        // The last is the one after the turn.
        let commits = count(&log, |e| matches!(e, Event::Commit { .. }));
        assert_eq!(commits, saved);
    }
    Ok(())
}

/// Tesseract read this one surely: `one two three four five six`, `seven eight` and so on to twelve.
#[test]
fn a_photo_found_by_more_words_before_keeps_its_text() -> Result<()> {
    const ALL: &str = "one two three four five six seven eight nine ten eleven twelve";
    for (said, better) in [
        ("one two three four five six", false),
        // Run together, or read wrong, they are not found.
        (
            "one twothree four fivesix seven eightnine ten eleventwelve",
            false,
        ),
        (
            "onc two thnee four fjve six seven eight nine ten eleven twelve",
            false,
        ),
        (ALL, true),
        (
            "two four five six seven eight nine ten eleven twelve and a second paragraph",
            true,
        ),
    ] {
        let log = Log::default();
        let (mut mem, drawer) = read(1, &log, &cheap())?;
        let served = mem.served_text();
        let looked = look(&mut mem, &drawer, Mode::Text(said), "eng")?;
        assert_eq!(matches!(looked, Looked::Better { .. }), better, "{said}");
        assert_eq!(mem.served_text() == served, !better);
        if !better {
            assert_eq!(looked, Looked::Kept { read: true });
        }
    }
    Ok(())
}

#[test]
fn a_photo_without_a_word_for_the_own_reader_keeps_its_text() -> Result<()> {
    for said in ["", "— ·"] {
        let log = Log::default();
        let (mut mem, drawer) = read(2, &log, &cheap())?;
        let (served, coverage) = (mem.served.clone(), mem.coverage.clone());
        assert_eq!(
            look(&mut mem, &drawer, Mode::Text(said), "eng")?,
            Looked::Kept { read: true }
        );
        assert_eq!((&mem.served, &mem.coverage), (&served, &coverage));
        assert_eq!(mem.served_text(), "maybe a word\n");
        log.borrow_mut().clear();
        assert_eq!(
            look(&mut mem, &drawer, Mode::Normal, "eng")?,
            Looked::Kept { read: false }
        );
        assert_eq!(work(&log), 0, "asked once");
        run_routed(&mut mem, &drawer, Mode::Normal, &cheap())?;
        assert_eq!((work(&log), &mem.served), (0, &served));
    }
    Ok(())
}

#[test]
fn a_photo_the_own_reader_fails_on_keeps_its_text_and_is_not_counted_yet() -> Result<()> {
    for (mode, reason) in [
        (Mode::Hang, "recognition time-out"),
        (Mode::Die, "recognition runner died"),
        (Mode::Tail, "recognition runner died"),
    ] {
        let log = Log::default();
        let (mut mem, drawer) = read(2, &log, &cheap())?;
        let served = mem.served.clone();
        let Looked::Failed(failed) = look(&mut mem, &drawer, mode, "eng")? else {
            panic!("{mode:?} is a failure");
        };
        assert_eq!((failed.reason, &mem.served), (reason, &served));
        assert_eq!(failed.key, photo_key(&FP));
        assert!(!mem.rows.contains_key(&failed.key), "the caller counts it");
        assert!(!photo_settled(Some(&failed.counts)));
        // Counted three times it is settled, two times where the reader ended.
        let mut counts = failed.counts;
        for _ in 0..2 {
            mem.rows.insert(failed.key.clone(), counts.clone());
            if let Looked::Failed(again) = look(&mut mem, &drawer, mode, "eng")? {
                counts = again.counts;
            }
        }
        assert!(photo_settled(Some(&counts)));
    }
    let log = Log::default();
    let (mut mem, drawer) = read(2, &log, &cheap())?;
    let looked = look(&mut mem, &drawer, Mode::Unavailable, "eng")?;
    assert!(matches!(looked, Looked::Unavailable(_)));
    assert_eq!(mem.served_text(), "maybe a word\n");
    Ok(())
}

#[test]
fn a_scanned_picture_is_left_to_tesseract() -> Result<()> {
    // Tesseract's run says so while it has the pixels. An index from before is looked at once.
    for (options, opened) in [(cheap(), 0), (personal(Route::Cheap), 1)] {
        let log = Log::default();
        let (mut mem, drawer) = read(255, &log, &options)?;
        let served = mem.served.clone();
        for opened in [opened, 0] {
            log.borrow_mut().clear();
            assert_eq!(
                look(&mut mem, &drawer, Mode::Normal, "eng")?,
                Looked::Kept { read: false }
            );
            assert_eq!(work(&log), opened);
        }
        assert_eq!(mem.served, served);
    }
    Ok(())
}

#[test]
fn a_photo_that_is_gone_or_changed_keeps_its_text() -> Result<()> {
    let openings: [Refusal; 2] = [|| Opened::Unavailable, || Opened::ChangedBefore];
    for opening in openings {
        let log = Log::default();
        let (mut mem, drawer) = read(2, &log, &cheap())?;
        let served = mem.served.clone();
        mem.opening = Some(opening);
        assert_eq!(look(&mut mem, &drawer, Mode::Normal, "eng")?, Looked::Later);
        assert_eq!((&mem.served, mem.waits), (&served, 0));
        assert_eq!(mem.outcome, "full");
    }
    Ok(())
}

#[test]
fn other_languages_are_read_by_tesseract_first() -> Result<()> {
    let photo = photo_maker("deu+eng");
    assert!(jsr_record::one_reader(&photo), "{photo}");
    assert!(photo_for(&photo, "deu+eng") && !photo_for(&photo, "eng"));
    assert!(!photo_for(&scan_model::maker(), "deu+eng"));
    assert!(Route::Cheap.serves(&photo, Some("deu+eng")));
    assert!(!Route::Cheap.serves(&photo, Some("ell")));
    assert!(!Route::Cheap.serves(&photo, None));
    assert!(!Route::Cheap.serves(&scan_model::maker(), Some("deu+eng")));
    // Without Tesseract the own reader has nothing to do again.
    assert!(Route::Heavy.serves(&photo, None));
    assert!(!crate::earlier_steps(&photo));
    // Chosen again: Tesseract's text, then a second look.
    let log = Log::default();
    let (mut mem, drawer) = read(2, &log, &cheap())?;
    look(&mut mem, &drawer, Mode::Normal, "deu")?;
    assert_eq!(mem.served_text(), "word2\n");
    run_routed(&mut mem, &drawer, Mode::Normal, &cheap())?;
    assert_eq!(mem.served_text(), "maybe a word\n");
    let looked = look(&mut mem, &drawer, Mode::Normal, "eng")?;
    assert_eq!(looked, Looked::Better { read: true });
    Ok(())
}

#[test]
fn the_own_reader_is_asked_only_for_languages_it_can_write() {
    for yes in [
        "deu+eng",
        "rus",
        "jpn_vert+eng",
        "kor",
        "chi_sim",
        "uzb_cyrl",
    ] {
        assert!(scan_model::writes(yes), "{yes}");
    }
    for no in [
        "ell", "deu+ell", "vie", "ara", "hin", "tha", "uzb", "yor", "", "deu+",
    ] {
        assert!(!scan_model::writes(no), "{no}");
    }
}

#[test]
fn a_photographed_page_is_known_by_its_edges() {
    use crate::stage::photo_pages::camera;
    // Width and height, the gray of the edge, of the middle, and of a third part of the width.
    let page = |w: u32, h: u32, edge: u8, middle: u8| {
        let gray = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let inside = x * 10 > w && x * 10 < w * 9 && y * 10 > h && y * 10 < h * 9;
                if inside { middle } else { edge }
            })
            .collect();
        Pixels {
            width: w,
            height: h,
            gray,
            notes: String::new(),
        }
    };
    assert!(camera(&page(900, 1200, 120, 230)), "a page on a table");
    assert!(camera(&page(900, 1200, 200, 210)), "a page in dim light");
    assert!(
        camera(&page(900, 1200, 235, 100)),
        "a bright wall around a dark sign"
    );
    assert!(!camera(&page(900, 1200, 255, 250)), "a scan");
    assert!(
        !camera(&page(900, 1200, 255, 90)),
        "a dark picture on a scanned page"
    );
    assert!(!camera(&page(900, 1200, 235, 230)), "an even gray scan");
    // Smaller and longer than the grid it is measured on.
    assert!(camera(&page(5, 3000, 100, 200)) && !camera(&page(40, 3, 255, 255)));
    assert!(!camera(&page(0, 0, 0, 0)));
}
