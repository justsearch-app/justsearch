#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_engine::{Engine, GeneratedSource, Index, Kind, Options};
use jsr_store::{Reader, Writer, disk::Disk, memory::MemoryDisk};
use std::{path::PathBuf, sync::Arc};

#[test]
fn row_form_numbers_and_malformed_markers_are_distinct_and_refused_intact() {
    let base = Arc::new(MemoryDisk::new());
    let mut e = Engine::on_disk(base.clone(), Options::default()).unwrap();
    e.run(
        &[PathBuf::from("root")],
        &GeneratedSource {
            files: 1,
            changed: 0,
        },
        &mut std::io::sink(),
    )
    .unwrap();
    drop(e);
    let cases = [
        (None, Kind::AnotherForm),
        (Some(999u32.to_le_bytes().to_vec()), Kind::AnotherForm),
        // Row form 2, before the pages rows of form 3.
        (Some(2u32.to_le_bytes().to_vec()), Kind::AnotherForm),
        (Some(vec![]), Kind::Damaged),
        (Some(vec![1]), Kind::Damaged),
        (Some(vec![1, 0, 0, 0, 0]), Kind::Damaged),
    ];
    for (marker, kind) in cases {
        let disk = Arc::new(base.fork().unwrap());
        let mut writer = Writer::open(disk.clone(), Options::default().store()).unwrap();
        match marker {
            Some(bytes) => writer.put(b"engine-form", &bytes).unwrap(),
            None => writer.delete(b"engine-form").unwrap(),
        }
        writer.commit().unwrap();
        drop(writer);
        disk.create(
            "rec-99999999999999999999-00000000000000000000",
            b"abandoned",
        )
        .unwrap();
        let snapshot = || {
            disk.list()
                .unwrap()
                .into_iter()
                .map(|e| {
                    let bytes = disk.read(&e.name, 0, e.length as usize).unwrap();
                    (e.name, bytes)
                })
                .collect::<Vec<_>>()
        };
        let before = snapshot();
        let error = Engine::on_disk(disk.clone(), Options::default())
            .err()
            .unwrap();
        assert_eq!(error.kind, kind);
        let r = Reader::open(disk.clone(), Options::default().store()).unwrap();
        assert_eq!(Index::reader(r).err().unwrap().kind, kind);
        assert_eq!(snapshot(), before);
    }
}
