//! Pages that ran out of time (README, "A page's time").
use super::*;
use std::time::Duration;

fn heavy() -> Options {
    let mut options = personal(crate::Route::Heavy);
    options.bounds.ms = 60_000;
    options
}
fn notes(mem: &Mem) -> Result<String> {
    let served = mem.served_bytes();
    Ok(text(&Record::read(&served, served.len(), None)?, "notes")?.to_owned())
}
fn checked(mem: &Mem) -> Result<bool> {
    let served = mem.served_bytes();
    check(mem, &Record::read(&served, served.len(), None)?)
}
fn pages_of(fills: &[u8], log: &Log) -> (Mem, Script) {
    let numbers: Vec<String> = (1..=fills.len()).map(|n| n.to_string()).collect();
    let numbers: Vec<&str> = numbers.iter().map(String::as_str).collect();
    let draws: Vec<_> = fills.iter().map(|f| Draw::Pixels(*f, "")).collect();
    (Mem::new("picture", &numbers, log), Script::new(&draws, log))
}
/// A run whose turn has not come to the pages that once ran out of time.
fn run_early(mem: &mut Mem, drawer: &Script, mode: Mode, options: &Options) -> Result<()> {
    let mut session = session(mode, &mem.log);
    session.late(false);
    run_in(mem, drawer, session, options).map(|_| ())
}
/// One run over the place in this session, and what a slice of it would keep.
fn run_in(
    mem: &mut Mem,
    drawer: &Script,
    mut session: Session<Runner>,
    options: &Options,
) -> Result<crate::stage::SliceResult> {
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
    recognize(mem, &place, &mut session, drawer, options)?;
    session.close()?;
    let result = session.take_slice_result();
    for tried in &result.attempts {
        mem.count(&tried.key, &tried.counts)
            .map_err(StageError::Ledger)?;
    }
    mem.commit().map_err(StageError::Ledger)?;
    Ok(result)
}

#[test]
fn a_page_out_of_time_does_not_hide_the_rest_of_its_file() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2, 1], &log);
    run(&mut mem, &drawer, Mode::HangAbove(1), &heavy())?;
    assert!(mem.served_text().contains("word1"));
    assert!(
        notes(&mem)?.contains("page 2: not read in time"),
        "{}",
        notes(&mem)?
    );
    assert_eq!((mem.coverage.recognized, mem.coverage.waiting), (2, 1));
    assert!(checked(&mem)?);
    let before = mem.served.clone();
    log.borrow_mut().clear();
    // Read later, it joins the others, which are not read again.
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert_eq!(recognitions(&log), [2]);
    assert!(mem.served_text().contains("word2"));
    assert!(!notes(&mem)?.contains("not read in time"));
    assert_eq!((mem.coverage.recognized, mem.coverage.waiting), (3, 0));
    assert_ne!(mem.served, before, "another text needs another key");
    assert!(checked(&mem)?);
    Ok(())
}

#[test]
fn a_page_gets_more_time_after_each_try() -> Result<()> {
    // Seconds of work, and the runs until it is read.
    for (needs, runs) in [(50, 1), (200, 2), (800, 3)] {
        let log = Log::default();
        let (mut mem, drawer) = pages_of(&[1], &log);
        for n in 1..=runs {
            assert_eq!(mem.coverage.recognized, 0, "{needs} s, before run {n}");
            run(&mut mem, &drawer, Mode::Needs(needs), &heavy())?;
        }
        assert_eq!(mem.coverage.recognized, 1, "{needs} s");
    }
    Ok(())
}

#[test]
fn a_slow_computer_is_known_after_two_pages() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2, 3, 4, 5, 6], &log);
    run(&mut mem, &drawer, Mode::Needs(100), &heavy())?;
    assert_eq!((mem.coverage.recognized, mem.coverage.waiting), (4, 2));
    run(&mut mem, &drawer, Mode::Needs(100), &heavy())?;
    assert_eq!((mem.coverage.recognized, mem.coverage.waiting), (6, 0));
    Ok(())
}

#[test]
fn a_page_out_of_time_waits_for_the_pages_never_tried() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    run(&mut mem, &drawer, Mode::HangAbove(1), &heavy())?;
    log.borrow_mut().clear();
    run_early(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert!(recognitions(&log).is_empty());
    assert_eq!(mem.coverage.waiting, 1);
    assert!(mem.served_text().contains("word1"));
    Ok(())
}

#[test]
fn a_page_that_never_ends_leaves_the_others_found() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    for _ in 0..4 {
        run(&mut mem, &drawer, Mode::HangAbove(1), &heavy())?;
    }
    assert_eq!(recognitions(&log), [1, 2, 2, 2]);
    assert_eq!((mem.coverage.failed, mem.coverage.waiting), (1, 0));
    assert!(mem.served_text().contains("word1"));
    assert!(checked(&mem)?);
    Ok(())
}

#[test]
fn a_page_the_person_stopped_is_no_try() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1], &log);
    for _ in 0..4 {
        run(&mut mem, &drawer, Mode::Stopped, &heavy())?;
    }
    assert_eq!((mem.coverage.failed, mem.coverage.waiting), (0, 1));
    assert_eq!(
        mem.row(&recognize_attempt("picture", 1, &heavy())),
        Attempts::default()
    );
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert_eq!(mem.coverage.recognized, 1);
    Ok(())
}

/// #1323: a page drawn differently ended the whole run as damage.
#[test]
fn a_page_drawn_differently_is_that_pages_trouble_alone() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2, 3], &log);
    run(&mut mem, &drawer, Mode::HangAbove(1), &heavy())?;
    let other = Script::new(
        &[
            Draw::Pixels(1, ""),
            Draw::Pixels(9, ""),
            Draw::Pixels(3, ""),
        ],
        &log,
    );
    run(&mut mem, &other, Mode::Normal, &heavy())?;
    let said = mem.served_text();
    assert!(said.contains("word1") && said.contains("word3"), "{said}");
    assert!(!said.contains("word9"));
    assert!(checked(&mem)?);
    // Under a wider limit the same page may come out at another size: it is read as it is now.
    let mut wider = heavy();
    wider.bounds.pixels *= 2;
    run(&mut mem, &other, Mode::Normal, &wider)?;
    assert!(mem.served_text().contains("word9"));
    assert!(checked(&mem)?);
    Ok(())
}

/// What 0.9.0 left after three minutes by the clock on a slow computer: the page kept as if the
/// reader had died, and the text made without it.
fn given_up_by_an_earlier_program(log: &Log) -> Result<(Mem, Script)> {
    let (mut mem, drawer) = pages_of(&[1, 2], log);
    let mut classic = heavy();
    classic.default = false;
    for _ in 0..3 {
        run(&mut mem, &drawer, Mode::HangAbove(1), &classic)?;
    }
    mem.add(
        jsr_record::Recognized {
            pixels: pixel_hash(&pixels(2)),
            maker: scan_model::maker(),
            outcome: Recognition::Died,
        }
        .encode(FP, "", &[])?,
    );
    run(&mut mem, &drawer, Mode::Normal, &classic)?;
    assert!(notes(&mem)?.contains("page 2: recognition died"));
    Ok((mem, drawer))
}

#[test]
fn pages_an_earlier_program_gave_up_by_the_clock_are_read_again() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = given_up_by_an_earlier_program(&log)?;
    log.borrow_mut().clear();
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert_eq!(recognitions(&log), [2], "only the page given up is read");
    let said = mem.served_text();
    assert!(said.contains("word1") && said.contains("word2"), "{said}");
    assert!(checked(&mem)?);
    // Once: the next run finds nothing to do.
    let served = mem.served.clone();
    log.borrow_mut().clear();
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert!(recognitions(&log).is_empty());
    assert_eq!(mem.served, served);
    Ok(())
}

#[test]
fn a_page_given_up_twice_keeps_the_rest_and_ends() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = given_up_by_an_earlier_program(&log)?;
    log.borrow_mut().clear();
    for _ in 0..5 {
        run(&mut mem, &drawer, Mode::HangAbove(1), &heavy())?;
        assert!(mem.served_text().contains("word1"));
        assert!(checked(&mem)?);
    }
    assert_eq!(recognitions(&log), [2, 2, 2]);
    assert_eq!((mem.coverage.failed, mem.coverage.waiting), (1, 0));
    Ok(())
}

#[test]
fn a_page_the_reader_died_on_is_not_read_again() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1], &log);
    for _ in 0..2 {
        run(&mut mem, &drawer, Mode::Die, &heavy())?;
    }
    log.borrow_mut().clear();
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert!(recognitions(&log).is_empty());
    assert!(!crate::given_up_before(mem.coverage.reasons.keys()));
    Ok(())
}

/// Only what the index itself holds can be damaged: the word sends a person to make it again.
#[test]
fn a_computer_without_memory_is_no_damaged_index() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1], &log);
    let failed = run(&mut mem, &drawer, Mode::NoMemory, &heavy());
    assert!(
        matches!(failed, Err(StageError::Own(crate::Error::Operation(_)))),
        "{failed:?}"
    );
    Ok(())
}

/// A computer that needs longer for every page reads them all, also after a stop.
#[test]
fn a_slow_computer_gets_through_after_a_stop() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2, 3, 4], &log);
    for (read, stopped) in [(2, false), (4, false)] {
        let mut session = session(Mode::Needs(100), &log);
        session.limit(|| false, true);
        let result = run_in(&mut mem, &drawer, session, &heavy())?;
        assert_eq!(
            (mem.coverage.recognized, result.stopped.is_some()),
            (read, stopped)
        );
    }
    Ok(())
}

/// A page drawn differently each time cannot be read, and is not drawn for ever.
#[test]
fn a_page_drawn_differently_is_given_up_in_the_end() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    run(&mut mem, &drawer, Mode::HangAbove(1), &heavy())?;
    let other = Script::new(&[Draw::Pixels(1, ""), Draw::Pixels(9, "")], &log);
    log.borrow_mut().clear();
    for _ in 0..6 {
        run(&mut mem, &other, Mode::Normal, &heavy())?;
    }
    assert_eq!(count(&log, |e| *e == Event::Draw(2)), 3);
    assert_eq!((mem.coverage.failed, mem.coverage.waiting), (1, 0));
    assert!(mem.served_text().contains("word1"));
    assert!(checked(&mem)?);
    Ok(())
}

/// The first page a helper draws has more time as well, once drawing it took too long.
#[test]
fn a_page_drawn_too_slowly_gets_more_time_from_the_start() -> Result<()> {
    let log = Log::default();
    let mut mem = Mem::new("picture", &["1"], &log);
    let drawer = Script::new(&[Draw::Slow(1, 100)], &log);
    for read in [0, 1] {
        run(&mut mem, &drawer, Mode::Normal, &heavy())?;
        assert_eq!(mem.coverage.recognized, read);
    }
    Ok(())
}

/// A reader that will not end says nothing about the page it read.
#[test]
fn a_reader_that_does_not_end_blames_no_page() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1], &log);
    for _ in 0..3 {
        run(&mut mem, &drawer, Mode::Stuck, &heavy())?;
    }
    assert_eq!((mem.coverage.failed, mem.coverage.waiting), (0, 1));
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert_eq!(mem.coverage.recognized, 1);
    Ok(())
}

/// The first page of a run has all the time there is, so ending with it was a full try. One that
/// began later was only cut short, and begins the next time.
#[test]
fn a_page_longer_than_every_run_is_not_begun_for_ever() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    let mut options = heavy();
    options.bounds.ms = 1;
    for (first, waiting) in [((1, 1), 2), ((2, 1), 2), ((3, 1), 1)] {
        let mut session = session(Mode::Stopped, &log);
        session.turn(|| false, || false);
        run_in(&mut mem, &drawer, session, &options)?;
        assert_eq!(
            (
                mem.coverage.failed + mem.coverage.waiting,
                mem.coverage.waiting
            ),
            (2, waiting),
            "{first:?}"
        );
    }
    Ok(())
}

/// What ends a page under way: the person at once, the end of its share only after the usual
/// time, and for the first page only the end of the run.
#[test]
fn a_page_under_way_ends_with_its_share_and_the_first_one_with_the_run() {
    let usual = std::time::Duration::from_millis(30);
    let over = |share: bool, whole: bool| {
        let mut session = session(Mode::Normal, &Log::default());
        session.turn(move || share, move || whole);
        [0, 1].map(|_| {
            let cut = session.cut(usual);
            let at_once = (cut.stop)();
            std::thread::sleep(usual);
            (at_once, (cut.stop)(), cut.full_try())
        })
    };
    assert_eq!(
        over(true, false),
        [(false, false, true), (false, true, false)]
    );
    assert_eq!(
        over(true, true),
        [(false, true, true), (false, true, false)]
    );
    let mut stopped = session(Mode::Normal, &Log::default());
    stopped.stop_when(|| true);
    let cut = stopped.cut(usual);
    assert!((cut.stop)() && !cut.full_try());
}

/// The others of its file were never tried: they do not wait as if they had been.
#[test]
fn only_the_page_that_ran_out_of_time_is_said_to_be_late() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[2, 1, 1], &log);
    let mut session = session(Mode::HangAbove(1), &log);
    let drawn = log.clone();
    // The run ends after the first page.
    session.limit(move || drawn.borrow().contains(&Event::Recognize(2)), false);
    run_in(&mut mem, &drawer, session, &heavy())?;
    assert_eq!(mem.coverage.waiting, 3);
    assert_eq!(mem.coverage.reasons["recognition time-out"], 1);
    Ok(())
}

/// The same for a file read anew after another reader or other languages were chosen.
#[test]
fn pages_given_up_by_the_clock_in_a_second_reading_are_read_again_once() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    let follows = format!("-r{:x}", Sha256::digest(CHEAP.as_bytes()));
    let second = crate::stage::edition(&scan_model::maker(), &follows);
    let mut classic = heavy();
    let request = decide::with_drawing(
        scan_model::drawing("picture"),
        reader_maker("picture"),
        &classic,
        second.clone(),
    );
    classic.default = false;
    for (page, pixels) in [(1, pixel_hash(&pixels(1))), (2, pixel_hash(&pixels(2)))] {
        let row = attempt_key(&FP, b"recognize", &pixels, &second, &request.reset);
        let spent = Attempts {
            deaths: 0,
            timeouts: 3,
        };
        mem.rows.insert(row, spent.encode());
        mem.add(
            jsr_record::Recognized {
                pixels,
                maker: second.clone(),
                outcome: Recognition::Died,
            }
            .encode(FP, "", &[])?,
        );
        assert!(page > 0);
    }
    mem.coverage.requested.insert(second, 2);
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert_eq!(recognitions(&log), [1, 2]);
    assert!(mem.served_text().contains("word2"));
    log.borrow_mut().clear();
    run(&mut mem, &drawer, Mode::Normal, &heavy())?;
    assert!(recognitions(&log).is_empty());
    Ok(())
}

/// A page 0.9.0 could not draw in a minute hid its whole file.
#[test]
fn a_page_an_earlier_program_could_not_draw_in_time_is_drawn_again_once() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    let options = heavy();
    let drawing = scan_model::drawing("picture");
    let maker = scan_model::maker();
    let reader = reader_maker("picture");
    let request = decide::with_drawing(drawing, reader, &options, maker.clone());
    let row = attempt_key(&FP, b"draw", b"2", &request.drawing, &request.reset);
    let spent = Attempts {
        deaths: 0,
        timeouts: 3,
    };
    mem.rows.insert(row, spent.encode());
    mem.coverage.requested.insert(maker, 2);
    // Its own words, also for the page it had given up.
    let said = "drawing time-out".to_owned();
    mem.coverage.reasons.insert(said, 1);
    mem.coverage.failed = 1;
    assert!(crate::given_up_before(mem.coverage.reasons.keys()));
    run(&mut mem, &drawer, Mode::Normal, &options)?;
    assert_eq!(mem.coverage.recognized, 2);
    let text = mem.served_text();
    assert!(text.contains("word1") && text.contains("word2"), "{text}");
    assert!(checked(&mem)?);
    log.borrow_mut().clear();
    run(&mut mem, &drawer, Mode::Normal, &options)?;
    assert!(recognitions(&log).is_empty());
    Ok(())
}

/// It may be as slow as it was. The rest of the file is found all the same.
#[test]
fn a_file_an_earlier_program_hid_shows_what_can_be_read() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[1, 2], &log);
    let options = heavy();
    let maker = scan_model::maker();
    let (drawing, reader) = (scan_model::drawing("picture"), reader_maker("picture"));
    let request = decide::with_drawing(drawing, reader, &options, maker.clone());
    let slow = pixel_hash(&pixels(2));
    let row = attempt_key(&FP, b"recognize", &slow, &maker, &request.reset);
    let (deaths, timeouts) = (0, 3);
    mem.rows.insert(row, Attempts { deaths, timeouts }.encode());
    let outcome = Recognition::Died;
    let given_up = jsr_record::Recognized {
        pixels: slow,
        maker: maker.clone(),
        outcome,
    };
    mem.add(given_up.encode(FP, "", &[])?);
    mem.coverage.requested.insert(maker, 2);
    mem.coverage.reasons.insert("recognition died".into(), 1);
    mem.coverage.failed = 1;
    run(&mut mem, &drawer, Mode::HangAbove(1), &options)?;
    let text = mem.served_text();
    assert!(text.contains("word1") && !text.contains("word2"), "{text}");
    assert_eq!(mem.coverage.waiting, 1);
    run(&mut mem, &drawer, Mode::Normal, &options)?;
    assert!(mem.served_text().contains("word2"));
    assert!(checked(&mem)?);
    Ok(())
}

/// Tesseract is stopped as well, and nothing is counted against the page.
#[test]
fn a_page_tesseract_reads_ends_with_a_stop_and_is_no_try() -> Result<()> {
    let log = Log::default();
    let (mut mem, drawer) = pages_of(&[5], &log);
    let options = Options {
        default: true,
        ..routed(crate::Route::Cheap)
    };
    for stopped in [true, true, true, true, false] {
        let mut session =
            session(Mode::Normal, &log).with_cheap(Box::new(ScriptCheap { log: log.clone() }));
        session.stop_when(move || stopped);
        run_in(&mut mem, &drawer, session, &options)?;
        let late = mem.coverage.reasons.contains_key("recognition time-out");
        assert_eq!((mem.coverage.waiting, late), (1, !stopped));
    }
    Ok(())
}

/// Where a page takes long, what was read is saved and found before sixteen pages are over, and
/// never between a file's last page and its text.
#[test]
fn slow_pages_are_saved_by_time() -> Result<()> {
    let commits = |save_after: Duration| -> Result<Vec<Event>> {
        let log = Log::default();
        let (mut mem, drawer) = pages_of(&[1, 2, 3], &log);
        let mut session = session(Mode::Normal, &log);
        session.save_after = save_after;
        run_in(&mut mem, &drawer, session, &heavy())?;
        assert!(checked(&mem)?);
        let log = log.borrow();
        let all = log.iter().filter(|e| matches!(e, Event::Commit { .. }));
        Ok(all.take(3).cloned().collect())
    };
    let commit = |pages, served| Event::Commit {
        drawn: pages,
        recognized: pages,
        served,
    };
    assert_eq!(
        commits(Duration::ZERO)?,
        [commit(1, false), commit(2, false), commit(3, true)]
    );
    assert_eq!(commits(Duration::from_secs(3600))?[0], commit(3, true));
    Ok(())
}
