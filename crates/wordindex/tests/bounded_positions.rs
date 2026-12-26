//! A position block straddling a directory window used to reload two windows
//! per matching document. Count repeated reads, not wall time.
use jsr_wordindex::{
    Document, Limits, Piece, Query, ReadAt, Result, Totals, View, Word, build, each_match,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    io,
};

struct Meter {
    bytes: Vec<u8>,
    chunks: RefCell<BTreeMap<(u64, usize), usize>>,
}
impl ReadAt for Meter {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn read_at(&self, at: u64, bytes: &mut [u8]) -> io::Result<()> {
        if bytes.len() >= 512 {
            *self
                .chunks
                .borrow_mut()
                .entry((at, bytes.len()))
                .or_default() += 1;
        }
        self.bytes.read_at(at, bytes)
    }
}

#[test]
fn common_phrase_keeps_the_directory_work_per_block() -> Result<()> {
    // At least two full directory windows and one more document block.
    let docs: Vec<_> = (0_u32..8448)
        .map(|id| Document {
            identity: id.to_be_bytes().to_vec(),
            name: vec![],
            body: vec![
                Word {
                    text: "north".into(),
                    position: 0,
                },
                Word {
                    text: "north".into(),
                    position: 1,
                },
                Word {
                    text: "shore".into(),
                    position: if id % 11 == 0 { 4 } else { 2 },
                },
            ],
        })
        .collect();
    let mut bytes = Vec::new();
    build(&docs, &mut bytes, Limits::default())?;
    let meter = Meter {
        bytes,
        chunks: RefCell::new(BTreeMap::new()),
    };
    let piece = Piece::open(&meter, Limits::default())?;
    let dead = BTreeSet::from([0, 31, 4095, 4096, 4098, 8191, 8193]);
    let live = docs.len() as u64 - dead.len() as u64;
    let totals = Totals {
        documents: live,
        field_lengths: [0, live * 3],
    };
    let words = vec!["north".into(), "shore".into()];
    let query = Query {
        words: words.clone(),
        phrases: vec![words],
    };
    let mut actual = vec![];
    each_match(
        &[View {
            piece: &piece,
            dead: &dead,
        }],
        &query,
        totals,
        |hit| {
            assert_eq!(hit.identity, hit.document.to_be_bytes());
            actual.push(hit.document);
            Ok(())
        },
    )?;
    let expected: Vec<_> = (0..docs.len() as u32)
        .filter(|id| !dead.contains(id) && id % 11 != 0)
        .collect();
    assert_eq!(actual, expected);
    let chunks = meter.chunks.borrow();
    let most = chunks.values().max().copied().unwrap_or_default();
    assert!(most <= 16, "read the same large range {most} times");
    eprintln!(
        "{} phrase hits, most repeated large range: {most}",
        actual.len()
    );
    Ok(())
}
