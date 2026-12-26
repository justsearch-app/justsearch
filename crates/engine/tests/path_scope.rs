//! An exact path and its descendants form one range of stored place keys.
use jsr_engine::{
    Engine, Folder, Index, Input, Options, Result, SearchFilter, SearchOrder, Source, SourceEvent,
    SourceFile,
};
use jsr_store::{disk::Disk, memory::MemoryDisk};
use std::{path::PathBuf, sync::Arc};

struct Neighbours;
impl Source for Neighbours {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        let inside = [
            b"doc/alpha.txt".to_vec(),
            b"doc/inner/bravo.txt".to_vec(),
            b"doc/\xff.txt".to_vec(),
        ];
        let siblings = (0..2048).map(|n| format!("doc-copy/{n:04}.txt").into_bytes());
        Ok(Box::new(
            inside
                .into_iter()
                .chain(siblings)
                .enumerate()
                .map(|(i, path)| {
                    Ok(SourceEvent::File(SourceFile {
                        path,
                        size: 150,
                        mtime: i as i128 + 1,
                    }))
                }),
        ))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
        Ok(Input::Generated(
            format!("north shore {}", String::from_utf8_lossy(path)).into_bytes(),
        ))
    }
}

#[test]
fn one_directory_does_not_read_its_large_similarly_named_neighbour() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let o = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut e = Engine::on_disk(disk.clone(), o.clone())?;
    e.run(&[PathBuf::from("root")], &Neighbours, &mut std::io::sink())?;
    drop(e);
    let index = Index::reader(jsr_store::Reader::open(disk.clone(), o.store())?)?;
    let filter = |path: &[u8]| SearchFilter {
        path: Some((index.folders[0].id, path.to_vec())),
        ..SearchFilter::default()
    };
    let before = disk.stats()?;
    let chosen = index.search_scope(&filter(b"doc"), None)?;
    let delta = disk.stats()? - before;
    assert_eq!(chosen.allowed.as_ref().map(|k| k.len()), Some(3));
    assert!(delta.read_bytes < 128 * 1024, "{delta:?}");
    eprintln!("bytes for three of 2051 places: {}", delta.read_bytes);
    for (name, count) in [
        (b"".as_slice(), 2051),
        (b"do", 0),
        (b"doc/inner", 1),
        (b"doc/\xff.txt", 1),
        (b"doc-copy", 2048),
        (b"doc-copy/0000.txt", 1),
    ] {
        let s = index.search_scope(&filter(name), None)?;
        assert_eq!(s.allowed.as_ref().map(|k| k.len()), Some(count), "{name:?}");
    }
    let quoted = index.search_scope(&filter(b"doc"), Some("\"north shore\""))?;
    assert_eq!(quoted.allowed, chosen.allowed);
    let mut limited = filter(b"doc");
    limited.changed_from = Some(2);
    limited.changed_to = Some(2);
    let (_, list) = index.rank_filtered_words("north", &limited, SearchOrder::Newest, 10)?;
    assert_eq!(list.count, 1);
    let hits = list.hits(0, 10)?;
    assert_eq!(hits[0].0.path, "doc/inner/bravo.txt");
    Ok(())
}

#[test]
fn date_order_looks_up_few_hits_then_switches_to_a_scan() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let o = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut e = Engine::on_disk(disk.clone(), o.clone())?;
    e.run(&[PathBuf::from("root")], &Neighbours, &mut std::io::sink())?;
    drop(e);
    let index = Index::reader(jsr_store::Reader::open(disk.clone(), o.store())?)?;
    let filter = SearchFilter::default();
    // Account for the word pieces separately. The same two queries need
    // their directories and postings even with no date ordering.
    let before = disk.stats()?;
    for q in ["alpha", "landlocked"] {
        index.rank_filtered_words(q, &filter, SearchOrder::Relevance, 2)?;
    }
    let word_bytes = (disk.stats()? - before).read_bytes;
    for (order, first, last) in [
        (SearchOrder::Newest, 2047, 0),
        (SearchOrder::Oldest, 0, 2047),
    ] {
        let before = disk.stats()?;
        let (_, found) = index.rank_filtered_words("alpha", &filter, order, 2)?;
        let (_, absent) = index.rank_filtered_words("landlocked", &filter, order, 2)?;
        let delta = disk.stats()? - before;
        assert_eq!(found.count, 1);
        assert_eq!(found.hits(0, 1)?[0].0.path, "doc/alpha.txt");
        assert_eq!(absent.count, 0);
        eprintln!(
            "bytes for one match and one miss by date: {}",
            delta.read_bytes
        );
        assert!(
            delta.read_bytes <= word_bytes + 64 * 1024,
            "{delta:?}, words: {word_bytes}"
        );
        let before = disk.stats()?;
        let (_, broad) = index.rank_filtered_words("copy", &filter, order, 2048)?;
        let delta = disk.stats()? - before;
        assert_eq!(broad.count, 2048);
        assert_eq!(
            broad.hits(0, 1)?[0].0.path,
            format!("doc-copy/{first:04}.txt")
        );
        assert_eq!(
            broad.hits(2047, 1)?[0].0.path,
            format!("doc-copy/{last:04}.txt")
        );
        eprintln!("bytes for 2048 matches by date: {}", delta.read_bytes);
        assert!(delta.read_bytes < 6 * 1024 * 1024, "{delta:?}");
    }
    Ok(())
}

struct Boundary(Vec<u8>);
impl Source for Boundary {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        let before = std::iter::once(b"before.txt".to_vec());
        let ordinary = (0..255).map(|i| format!("dir/{i:04}.txt").into_bytes());
        let last = [
            self.0.clone(),
            b"dir/z.txt".to_vec(),
            b"dir-copy/a.txt".to_vec(),
        ];
        Ok(Box::new(before.chain(ordinary).chain(last).map(|path| {
            Ok(SourceEvent::File(SourceFile {
                path,
                size: 11,
                mtime: 1,
            }))
        })))
    }
    fn open(&self, _: &Folder, _: &[u8]) -> std::io::Result<Input> {
        Ok(Input::Generated(b"north shore".to_vec()))
    }
}

fn boundary() -> Result<(Index, SearchFilter)> {
    let o = Options::default();
    let limit = o.store().block_bytes;
    // The store permits a key strictly below its byte limit. A place
    // starts with its namespace, 8-byte root number and separator.
    let mut path = b"dir/".to_vec();
    while path.len() + 200 + 11 < limit {
        path.extend_from_slice(&[b'm'; 192]);
        path.push(b'/');
    }
    path.resize(limit - 11 - 4, b'm');
    path.extend_from_slice(b".txt");
    let disk = Arc::new(MemoryDisk::new());
    let mut engine = Engine::on_disk(disk.clone(), o.clone())?;
    engine.run(
        &["root".into()],
        &Boundary(path.clone()),
        &mut std::io::sink(),
    )?;
    drop(engine);
    let r = jsr_store::Reader::open(
        disk,
        jsr_store::Options {
            max_item_bytes: limit,
            ..o.store()
        },
    )?;
    r.check()?;
    let index = Index::reader(r)?;
    let filter = SearchFilter {
        path: Some((index.folders[0].id, path)),
        ..SearchFilter::default()
    };
    Ok((index, filter))
}

#[test]
fn boundary_exact_path_and_oversized_absence() -> Result<()> {
    let (index, mut filter) = boundary()?;
    let scope = index.search_scope(&filter, None)?;
    assert_eq!(scope.allowed.as_ref().map(|keys| keys.len()), Some(1));
    let (folder, mut path) = filter.path.take().unwrap();
    let hit = index.rank_words("shore", scope.allowed.as_ref(), SearchOrder::Newest, 1)?;
    assert_eq!(hit.count, 1);
    assert_eq!(hit.hits(0, 1)?[0].0.path_bytes, path);
    path.push(b'x');
    filter.path = Some((folder, path));
    let missing = index.search_scope(&filter, Some("\"north shore\""))?;
    assert_eq!(missing.allowed.as_ref().map(|keys| keys.len()), Some(0));
    assert_eq!(missing.vectors, Some(0));
    assert!(missing.quoted);
    Ok(())
}

#[test]
fn boundary_last_key_on_a_filtered_page() -> Result<()> {
    let (index, mut filter) = boundary()?;
    let (folder, _) = filter.path.take().unwrap();
    filter.path = Some((folder, b"dir".to_vec()));
    let scope = index.search_scope(&filter, None)?;
    assert_eq!(scope.allowed.as_ref().map(|keys| keys.len()), Some(257));
    let words = index.rank_words("shore", scope.allowed.as_ref(), SearchOrder::Relevance, 257)?;
    assert_eq!(words.count, 257);
    assert!(
        words
            .hits(0, 257)?
            .iter()
            .any(|(hit, _)| hit.path == "dir/z.txt")
    );
    Ok(())
}
