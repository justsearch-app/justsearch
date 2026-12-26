//! A hit handed back to its list is given again for its own file only.
use jsr_engine::{
    Engine, Folder, Index, Input, Options, Result, SearchFilter, SearchOrder, Source, SourceEvent,
    SourceFile,
};
use jsr_store::{disk::Disk, memory::MemoryDisk};
use std::{path::PathBuf, sync::Arc};

struct Two;
impl Source for Two {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        Ok(Box::new(
            [b"often.txt".to_vec(), b"once.txt".to_vec()]
                .into_iter()
                .enumerate()
                .map(|(i, path)| {
                    Ok(SourceEvent::File(SourceFile {
                        path,
                        size: 60,
                        mtime: i as i128 + 1,
                    }))
                }),
        ))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
        let text: &[u8] = if path == b"often.txt" {
            b"harbour lantern harbour lantern harbour"
        } else {
            b"harbour and a long line of other words besides it"
        };
        Ok(Input::Generated(text.to_vec()))
    }
}

#[test]
fn a_hit_given_back_is_given_again_for_its_own_file_without_reading_it() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let o = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut e = Engine::on_disk(disk.clone(), o.clone())?;
    e.run(&[PathBuf::from("root")], &Two, &mut std::io::sink())?;
    drop(e);
    let index = Index::reader(jsr_store::Reader::open(disk.clone(), o.store())?)?;
    let filter = SearchFilter::default();
    let (_, mut list) =
        index.rank_filtered_words("harbour", &filter, SearchOrder::Relevance, 10)?;
    let fresh: Vec<_> = list
        .hits(0, 2)?
        .into_iter()
        .map(|(hit, rank)| (hit.path, hit.lines.len(), rank))
        .collect();
    assert_eq!(fresh[0].0, "often.txt");
    let (first, _) = list.hits(0, 1)?.pop().unwrap();
    list.give_back(0, first);
    let before = disk.stats()?;
    let again: Vec<_> = list
        .hits(0, 2)?
        .into_iter()
        .map(|(hit, rank)| (hit.path, hit.lines.len(), rank))
        .collect();
    assert_eq!(again, fresh);
    let given = disk.stats()? - before;
    // Only the second file was read.
    let before = disk.stats()?;
    list.hits(1, 1)?;
    assert_eq!(given.read_bytes, (disk.stats()? - before).read_bytes);
    // Handed back for the first file, it is not given for another one put first.
    let (first, _) = list.hits(0, 1)?.pop().unwrap();
    list.give_back(0, first);
    list.lift(|_, path| path == b"once.txt");
    let lifted: Vec<_> = list
        .hits(0, 2)?
        .into_iter()
        .map(|(hit, _)| hit.path)
        .collect();
    assert_eq!(lifted, ["once.txt", "often.txt"]);
    Ok(())
}
