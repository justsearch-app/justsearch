//! Long videos at more places than the first four, over the same small files.
use super::*;

const MORE: std::ops::RangeInclusive<u8> = 5..=12;

fn more(film: u8) -> Vec<(u8, u8)> {
    MORE.map(|n| (film, n)).collect()
}

#[test]
fn a_long_video_is_looked_at_more_closely_once_nothing_else_waits() -> Result<()> {
    let mut shelf = Shelf::new("closer")?;
    shelf.put("long.mp4", "l", 1)?;
    shelf.put("short.mp4", "s", 2)?;
    let slice = shelf.walk(false)?;
    let mut told = Told::default();
    assert!(shelf.look(&slice, &mut told)?);
    let first = [FOUR.map(|n| (b's', n)), FOUR.map(|n| (b'l', n))].concat();
    assert_eq!(told.asked, first);
    // It can be found by now: nobody waits for more pictures.
    assert_eq!(slice.facts().waiting_looks, 0);
    let before = shelf.place("long.mp4")?;
    assert_eq!(before.kind, FILM);

    let mut told = Told::default();
    assert_eq!(shelf.closer(&slice, &mut told, false)?, (false, 8));
    assert!(told.opened.is_empty(), "something else waits");
    // As a later version of the program meets it, too.
    let slice = shelf.walk(false)?;
    assert_eq!(shelf.engine.scenes_left()?, 8);
    assert_eq!(shelf.closer(&slice, &mut told, true)?, (true, 0));
    assert_eq!(told.asked, more(b'l'));
    assert_eq!(told.opened, [b'l']);
    // An earlier version finds the place as it left it.
    assert_eq!(shelf.place("long.mp4")?, before);

    // Once, also of a copy.
    shelf.put("copy.mkv", "l", 5)?;
    let slice = shelf.walk(false)?;
    let mut told = Told::default();
    shelf.look(&slice, &mut told)?;
    assert_eq!(shelf.closer(&slice, &mut told, true)?, (true, 0));
    assert!(told.asked.is_empty(), "{:?}", told.asked);
    Ok(())
}

#[test]
fn a_run_that_ends_between_two_places_goes_on_with_the_next() -> Result<()> {
    let mut shelf = Shelf::new("between")?;
    shelf.put("long.mp4", "l", 1)?;
    let slice = shelf.walk(false)?;
    let mut told = Told {
        most: Some((6, slice.clone())),
        ..Told::default()
    };
    // The run that found it goes on with it.
    shelf.look(&slice, &mut told)?;
    let (done, left) = shelf.closer(&slice, &mut told, true)?;
    assert!(!done && (1..8).contains(&left), "{left}");
    let slice = shelf.walk(false)?;
    let mut later = Told::default();
    assert_eq!(shelf.closer(&slice, &mut later, true)?, (true, 0));
    assert_eq!(later.asked.len() as u64, left);
    let all: BTreeSet<_> = told.asked.iter().chain(&later.asked).copied().collect();
    assert_eq!((all.len(), told.asked.len() + later.asked.len()), (12, 12));
    Ok(())
}

#[test]
fn a_long_video_written_to_meanwhile_keeps_no_place_of_another() -> Result<()> {
    let mut shelf = Shelf::new("rewritten")?;
    shelf.put("a.mp4", "m", 1)?;
    let mut told = Told {
        root: shelf.root.clone(),
        ..Told::default()
    };
    let slice = shelf.walk(false)?;
    shelf.look(&slice, &mut told)?;
    let served = shelf.place("a.mp4")?.served;
    let content = served.map(|served| served.fingerprint).unwrap_or_default();
    let content = Content::try_from(content).unwrap_or_default();
    assert_eq!(shelf.closer(&slice, &mut told, true)?, (true, 0));
    for n in 1..=12 {
        assert_eq!(shelf.engine.has_look(content, n)?, n < 7, "{n}");
    }
    Ok(())
}

#[test]
fn a_model_a_decoder_or_a_drive_that_fails_blames_no_place() -> Result<()> {
    let mut shelf = Shelf::new("blame")?;
    shelf.put("long.mp4", "l", 1)?;
    shelf.run(&mut Told::default())?;
    let slice = shelf.walk(false)?;
    let mut broken = Told {
        all_fail: true,
        ..Told::default()
    };
    // Nothing more for this run, and all of it for a later one.
    assert_eq!(shelf.closer(&slice, &mut broken, true)?, (true, 8));
    assert!(broken.asked.len() < 8, "{}", broken.asked.len());
    assert!(slice.facts().stopped[&WorkStage::Scenes].contains("ended"));
    let slice = shelf.walk(false)?;
    let mut gone = Told {
        decoder_gone: true,
        ..Told::default()
    };
    assert_eq!(shelf.closer(&slice, &mut gone, true)?, (true, 0));
    assert_eq!(slice.facts().stopped[&WorkStage::Scenes], film::NO_DECODER);
    let slice = shelf.walk(false)?;
    let mut slow = Told {
        drive_slow: true,
        ..Told::default()
    };
    assert_eq!(shelf.closer(&slice, &mut slow, true)?, (true, 0));
    assert_eq!(slice.facts().stopped[&WorkStage::Scenes], film::SLOW);
    let slice = shelf.walk(false)?;
    let mut told = Told::default();
    assert_eq!(shelf.closer(&slice, &mut told, true)?, (true, 0));
    assert_eq!(told.asked, more(b'l'));
    Ok(())
}

/// How long a run needs to see that nothing is missing: 500 videos of an hour. For a look at the time only.
#[test]
#[ignore = "a measurement"]
fn many_long_videos_cost_a_run_little() -> Result<()> {
    let mut shelf = Shelf::new("many")?;
    shelf.put("long.mp4", "h", 1)?;
    let slice = shelf.walk(false)?;
    shelf.look(&slice, &mut Told::default())?;
    let place = shelf.place("long.mp4")?;
    let mut work = Work::default();
    for n in 0..500_u32 {
        let mut content = [0; 32];
        content[..4].copy_from_slice(&n.to_le_bytes());
        for page in 1..=film::MOST_FRAMES {
            let look = Look::Values(&[1; jsr_look::DIMENSIONS]);
            shelf
                .engine
                .keep_look(&mut work, content, Some(page), look)?;
        }
        let mut one = place.clone();
        if let Some(served) = &mut one.served {
            served.fingerprint = content.to_vec();
        }
        let key = model::place_key(1, format!("{n}.mp4").as_bytes());
        shelf.engine.meet_scenes(&key, &one);
        shelf.engine.commit(&mut std::io::sink())?;
        shelf.engine.refs.clear();
    }
    let begun = Instant::now();
    let left = shelf.engine.scenes_left()?;
    println!("{left} left, seen in {:?}", begun.elapsed());
    Ok(())
}
