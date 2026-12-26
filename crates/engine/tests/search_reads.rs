//! Common-word searches retain the pages needed by all posting cursors.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{Engine, Folder, Index, Input, Options, Result, Source, SourceEvent, SourceFile};
use jsr_store::{disk::Disk, memory::MemoryDisk};
use std::{path::PathBuf, sync::Arc};

#[test]
fn common_words_read_each_piece_a_bounded_number_of_times() {
    const FILES: usize = 32768;
    struct CommonWords(String);
    impl Source for CommonWords {
        fn events(
            &self,
            _: &Folder,
            _: &Options,
        ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
            Ok(Box::new((0..FILES).map(|n| {
                Ok(SourceEvent::File(SourceFile {
                    path: format!("{n:08}.txt").into_bytes(),
                    size: 1024,
                    mtime: 1,
                }))
            })))
        }
        fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
            Ok(Input::Generated(
                format!("{} {}", self.0, String::from_utf8_lossy(path)).into_bytes(),
            ))
        }
    }
    let words: Vec<_> = (0..32).map(|n| format!("common{n:02}")).collect();
    let disk = Arc::new(MemoryDisk::new());
    let options = Options {
        now: Some(10_000_000_000),
        commit_every: FILES,
        ..Options::default()
    };
    let mut engine = Engine::on_disk(disk.clone(), options.clone()).unwrap();
    engine
        .run(
            &[PathBuf::from("root")],
            &CommonWords(words.join(" ")),
            &mut std::io::sink(),
        )
        .unwrap();
    drop(engine);
    let index =
        Index::reader(jsr_store::Reader::open(disk.clone(), options.store()).unwrap()).unwrap();
    let pieces = index.reader.pieces().unwrap();
    assert!(!pieces.is_empty());
    assert!(pieces.iter().all(|(_, length)| *length > 64 * 16_384));
    let piece_bytes: u64 = pieces.iter().map(|(_, length)| length).sum();
    let bound = piece_bytes + 1_048_576;
    for n in [3, 8, 32] {
        let query = words[..n].join(" ");
        let before = disk.stats().unwrap();
        let hits = index.search(&query, 10).unwrap();
        let read_bytes = (disk.stats().unwrap() - before).read_bytes;
        assert_eq!(hits.len(), 10);
        assert!(
            read_bytes <= bound,
            "{n} common words: read {read_bytes} bytes, bound {bound} (pieces {piece_bytes})"
        );
        println!("{n} common words: read {read_bytes} bytes, bound {bound} (pieces {piece_bytes})");
    }
}

#[test]
fn typing_reuses_dictionary_reads_across_prefixes() -> Result<()> {
    use jsr_engine::GeneratedSource;
    let disk = Arc::new(MemoryDisk::new());
    let options = Options {
        now: Some(10_000_000_000),
        commit_every: 256,
        ..Options::default()
    };
    let mut engine = Engine::on_disk(disk.clone(), options.clone())?;
    engine.run(
        &[PathBuf::from("root")],
        &GeneratedSource {
            files: 256,
            changed: 0,
        },
        &mut std::io::sink(),
    )?;
    drop(engine);
    let read = || Index::reader(jsr_store::Reader::open(disk.clone(), options.store())?);
    let index = read()?;
    let before = disk.stats()?;
    let first = index.typed("gener", |_| Ok(false), &|| true)?;
    let cold = disk.stats()? - before;
    let before = disk.stats()?;
    let next = index.typed("genera", |_| Ok(false), &|| true)?;
    let warm = disk.stats()? - before;
    assert_eq!(first.starts.as_deref(), Some("gener generated"));
    assert_eq!(next.starts.as_deref(), Some("genera generated"));
    let fresh = read()?;
    let before = disk.stats()?;
    assert_eq!(
        next.starts,
        fresh.typed("genera", |_| Ok(false), &|| true)?.starts
    );
    let reopened = disk.stats()? - before;
    assert!(
        warm.read_bytes * 2 < cold.read_bytes.min(reopened.read_bytes),
        "typing read {} bytes cold, {} after extending, {} on another snapshot",
        cold.read_bytes,
        warm.read_bytes,
        reopened.read_bytes
    );
    Ok(())
}
