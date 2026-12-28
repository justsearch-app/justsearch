//! A slice can end after any waiting place, not only between folders.
use super::*;
use jsr_store::memory::MemoryDisk;
use std::collections::BTreeSet;

fn generated(names: &[&str], files: u64) -> Result<Engine> {
    let mut engine = Engine::on_disk(Arc::new(MemoryDisk::new()), Options::default())?;
    let paths = names.iter().map(PathBuf::from).collect::<Vec<_>>();
    engine.run(
        &paths,
        &GeneratedSource { files, changed: 0 },
        &mut std::io::sink(),
    )?;
    Ok(engine)
}

fn full(engine: &mut Engine, number: u64, stopped: bool) -> Result<()> {
    let mut prior = BTreeMap::new();
    if stopped {
        prior.insert(
            WorkStage::Vectors,
            crate::PriorStop {
                reason: "unavailable".into(),
                runs: 1,
            },
        );
    }
    engine.slice = Some(Slice::new(
        crate::RunBounds::default(),
        false,
        number,
        Instant::now(),
        prior,
        || false,
        |_| Ok(()),
    )?);
    Ok(())
}

fn waiting(engine: &mut Engine, limit: usize) -> Result<Vec<Vec<u8>>> {
    let folders = folders(engine.writer.reader())?;
    let mut out = std::io::sink();
    let turn = Turn::of(engine.slice.as_deref());
    let mut ledger = MeaningLedger {
        engine,
        out: &mut out,
        folders: folders.into_iter(),
        page: None,
        turn,
        long: VecDeque::new(),
        summary_bytes: 0,
        replaced: None,
    };
    let mut keys = Vec::new();
    while keys.len() < limit {
        let Some((key, _)) = ledger.next_waiting()? else {
            break;
        };
        keys.push(key);
    }
    Ok(keys)
}

#[test]
fn full_slices_share_meaning_work_across_folders_and_pages() -> Result<()> {
    let files = Page::FIRST + 3;
    let mut engine = generated(&["z-last", "a-first", "m-middle"], files as u64)?;
    let listing = waiting(&mut engine, usize::MAX)?;
    assert_eq!(listing.len(), 3 * files);
    full(&mut engine, 4, true)?;
    // A prior runner failure still forms its probe queue in listing order.
    assert_eq!(waiting(&mut engine, usize::MAX)?, listing);
    full(&mut engine, 1, false)?;
    let keys = waiting(&mut engine, usize::MAX)?;
    let expected =
        (0..files).flat_map(|i| [&listing[i], &listing[files + i], &listing[2 * files + i]]);
    assert_eq!(keys.len(), listing.len());
    for (actual, next) in keys.iter().zip(expected) {
        assert_eq!(actual, next);
    }
    Ok(())
}

#[test]
fn the_first_meaning_turn_moves_even_when_light_runs_intervene() -> Result<()> {
    let mut engine = generated(&["left", "right"], 2)?;
    let listing = waiting(&mut engine, usize::MAX)?;
    for step in [1, 2] {
        let mut first = BTreeSet::new();
        for i in 0..8 {
            full(&mut engine, 1 + i * step, false)?;
            first.extend(waiting(&mut engine, 1)?);
        }
        assert_eq!(
            first,
            BTreeSet::from([listing[0].clone(), listing[2].clone()])
        );
    }
    Ok(())
}

#[test]
fn a_page_of_ineligible_rows_yields_before_another_page_is_read() -> Result<()> {
    let count = Page::FIRST + 1;
    let mut engine = generated(&["busy", "other"], count as u64)?;
    let listing = waiting(&mut engine, usize::MAX)?;
    let mut out = std::io::sink();
    let mut ledger = MeaningLedger {
        engine: &mut engine,
        out: &mut out,
        folders: Vec::new().into_iter(),
        page: None,
        turn: Turn::Listed,
        long: VecDeque::new(),
        summary_bytes: 0,
        replaced: None,
    };
    for key in &listing[..Page::FIRST] {
        assert!(ledger.save_try(
            key,
            LastTry {
                maker: jsr_meaning::MAKER.into(),
                cut: jsr_meaning::cut_version(),
                reason: "file failed".into(),
            }
        )?);
    }
    ledger.commit()?;
    full(&mut engine, 1, false)?;
    let keys = waiting(&mut engine, usize::MAX)?;
    assert_eq!(keys.len(), count + 1);
    assert_eq!(keys[0], listing[count]);
    assert_eq!(keys[1], listing[count - 1]);
    assert_eq!(keys[2..], listing[count + 1..]);
    Ok(())
}

/// Make the served text of these places count as long.
fn lengthen(engine: &mut Engine, keys: &[&Vec<u8>]) -> Result<()> {
    for key in keys {
        let row = engine.writer.reader().get(key)?.ok_or(damage("no row"))?;
        let old = Place::decode(&row)?;
        let mut long = old.clone();
        long.served.as_mut().ok_or(damage("not served"))?.lengths[1] = SHORT_WORDS + 1;
        engine.put(key, Some(&old), Some(&long), None, None)?;
    }
    engine.commit(&mut std::io::sink())
}

#[test]
fn short_files_come_first_and_every_long_file_still_comes() -> Result<()> {
    let mut engine = generated(&["left", "right"], 4)?;
    let listing = waiting(&mut engine, usize::MAX)?;
    let [a, b, c, d, e, f, g, h] = &listing[..] else {
        return Err(damage("expected eight files"));
    };
    lengthen(&mut engine, &[a, b, f])?;
    // No slice, light reuse and a probe keep the listing.
    assert_eq!(waiting(&mut engine, usize::MAX)?, listing);
    full(&mut engine, 1, true)?;
    assert_eq!(waiting(&mut engine, usize::MAX)?, listing);
    full(&mut engine, 1, false)?;
    let keys = waiting(&mut engine, usize::MAX)?;
    assert_eq!(keys[..5], [e, c, g, d, h].map(Clone::clone), "short ones");
    assert_eq!(keys[5..], [a, b, f].map(Clone::clone), "long ones");
    Ok(())
}

/// Six huge workbooks once kept 151 photos waiting for four slices.
#[test]
fn photos_get_their_part_from_the_first_long_file_on() -> Result<()> {
    let mut engine = generated(&["only"], 6)?;
    let listing = waiting(&mut engine, usize::MAX)?;
    lengthen(&mut engine, &[&listing[0], &listing[3]])?;
    for (number, order) in [(1, [1, 2, 4, 5, 0, 3]), (4, [0, 3, 1, 2, 4, 5])] {
        full(&mut engine, number, false)?;
        let slice = engine.slice.clone().ok_or(damage("fixture slice"))?;
        let turn = Turn::of(Some(&slice));
        assert_eq!(turn == Turn::LongFirst, number == 4);
        slice.last_stages(1);
        slice.work(WorkStage::Vectors, 1);
        let folders = folders(engine.writer.reader())?;
        let mut out = std::io::sink();
        let mut ledger = MeaningLedger {
            engine: &mut engine,
            out: &mut out,
            folders: folders.into_iter(),
            page: None,
            turn: if number == 4 { Turn::Long } else { turn },
            long: VecDeque::new(),
            summary_bytes: 0,
            replaced: None,
        };
        for at in order.into_iter().take(if number == 4 { 2 } else { 6 }) {
            let (key, _) = ledger.next_waiting()?.ok_or(damage("a file is missing"))?;
            assert_eq!(key, listing[at]);
            let share = slice.stage_left().as_secs();
            let long = at == 0 || at == 3;
            assert!(
                if long {
                    (500..=600).contains(&share)
                } else {
                    share > 800
                },
                "{at}: {share}"
            );
        }
    }
    Ok(())
}

#[test]
fn some_slices_take_long_files_first() -> Result<()> {
    let mut engine = generated(&["only"], 1)?;
    for step in [1, 2] {
        let mut long = 0;
        for i in 0..40 {
            full(&mut engine, 1 + i * step, false)?;
            let turn = Turn::of(engine.slice.as_deref());
            long += usize::from(turn == Turn::LongFirst);
            assert!(i > 0 || turn == Turn::ShortFirst, "the first index");
        }
        assert!((5..=15).contains(&long), "{long} of 40, step {step}");
    }
    Ok(())
}

#[test]
fn the_actual_prefix_turn_offers_long_books_before_the_entire_short_backlog() -> Result<()> {
    let mut engine = generated(&["left", "right"], 8)?;
    let listing = waiting(&mut engine, usize::MAX)?;
    lengthen(&mut engine, &[&listing[0], &listing[1], &listing[8]])?;
    full(&mut engine, 1, false)?;
    engine.vector_work.offer_prefix = true;
    engine.vector_work.short_credit = SHORTS_PER_PREVIEW;
    let order = waiting(&mut engine, usize::MAX)?;
    assert_eq!(
        order.first(),
        listing.first(),
        "make at least the first 64 passages usable"
    );
    assert!(
        order
            .iter()
            .take(8)
            .any(|p| p == &listing[1] || p == &listing[8]),
        "another long book must get a turn"
    );
    assert!(
        order
            .iter()
            .take(7)
            .any(|p| p == &listing[2] || p == &listing[9]),
        "do not lose short documents"
    );
    assert_eq!(order.len(), listing.len());
    assert_eq!(BTreeSet::from_iter(order), BTreeSet::from_iter(listing));
    Ok(())
}

#[test]
fn each_length_order_can_give_either_the_priority_or_the_ordinary_turn() -> Result<()> {
    let mut engine = generated(&["focus", "rest"], 1)?;
    for stride in [1, 2] {
        let mut turns = [false; 4];
        for i in 0..40 {
            full(&mut engine, 2 + stride * i, false)?;
            let slice = engine.slice.as_deref().ok_or(damage("fixture slice"))?;
            let long = Turn::of(Some(slice)) == Turn::LongFirst;
            let rest = priority::ordinary_turn(slice);
            turns[usize::from(long) * 2 + usize::from(rest)] = true;
        }
        assert_eq!(
            turns, [true; 4],
            "short and long order share turns, stride {stride}"
        );
    }
    Ok(())
}

#[test]
fn actual_full_ledger_passes_prefix_and_preferred_boundaries_to_the_stage() -> Result<()> {
    let mut engine = generated(&["focus", "rest"], 1)?;
    full(&mut engine, 1, false)?;
    let folders = folders(engine.writer.reader())?;
    let chosen = folders
        .iter()
        .find(|f| f.path.ends_with(b"focus"))
        .ok_or(damage("chosen folder is missing"))?;
    let chosen_band = model::place_prefix(chosen.id);
    engine.focus = Some(priority::Focus {
        root: chosen.path.clone(),
        relative: Vec::new(),
    });
    let mut ledger = MeaningLedger {
        engine: &mut engine,
        out: &mut std::io::sink(),
        folders: folders.into_iter(),
        page: None,
        turn: Turn::ShortFirst,
        long: VecDeque::new(),
        summary_bytes: 0,
        replaced: None,
    };
    assert!(
        ledger.spread_prefixes(),
        "an ordinary full slice must enable prefix rounds"
    );
    let (a, _) = ledger.next_waiting()?.ok_or(damage("no priority place"))?;
    assert!(a.starts_with(&chosen_band));
    assert!(
        ledger.listed_preferred(&a),
        "the stage must see the contiguous preferred group"
    );
    let (b, _) = ledger.next_waiting()?.ok_or(damage("no ordinary place"))?;
    assert!(!b.starts_with(&chosen_band));
    assert!(
        !ledger.listed_preferred(&b),
        "preferred must end before other folders"
    );
    Ok(())
}

#[test]
fn words_read_while_vectors_wait_leave_few_pieces() -> Result<()> {
    let options = Options {
        // Each file is a commit of its own.
        commit_bytes: 1,
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(MemoryDisk::new()), options)?;
    let source = GeneratedSource {
        files: 60,
        changed: 0,
    };
    full(&mut engine, 1, false)?;
    let out = &mut std::io::sink();
    let mut folders = [Folder {
        id: 1,
        path: b"/letters".to_vec(),
        seen: true,
        complete: true,
    }];
    engine.folder_row(&folders[0])?;
    engine.walk(0, &mut folders[0], &source, out)?;
    engine.commit(out)?;
    let mut pending = std::mem::take(&mut engine.read_plan).ordered(1);
    assert_eq!(pending.len(), 60);
    let slice = engine.slice.clone().ok_or_else(|| damage("no slice"))?;
    slice.work(WorkStage::Reading, 4);
    let mut none = |_: &mut Engine, _: Duration, _: &mut dyn Write| Ok(());
    engine.read_slice(&folders, &source, 0, &mut pending, true, &mut none, out)?;
    assert!(pending.is_empty());
    let pieces = engine.writer.reader().pieces()?.len();
    assert!(pieces <= CROWDED, "{pieces}");
    Ok(())
}
