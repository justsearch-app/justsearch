use jsr_wordindex::{
    Document, Limits, Piece, ReadAt, Result, View, Word, build, live_spellings_while,
};
use std::{cell::Cell, collections::BTreeSet, io};

// Count reads containing ordinary source terms in an unrelated alphabetic region,
// not implementation calls or wall-clock time. No counter is used by production.
struct CountFar {
    bytes: Vec<u8>,
    reads: Cell<u32>,
}
impl ReadAt for CountFar {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn read_at(&self, pos: u64, buf: &mut [u8]) -> io::Result<()> {
        self.bytes.read_at(pos, buf)?;
        let mark = b"sparebucket";
        if buf.windows(mark.len()).any(|x| x == mark) {
            self.reads.set(self.reads.get() + 1);
        }
        Ok(())
    }
}
#[test]
fn one_missing_name_does_not_read_an_unrelated_dictionary_region_for_each_possible_spelling()
-> Result<()> {
    let mut list = vec![
        String::from("sarić"),
        String::from("šarić"),
        String::from("žother"),
    ];
    for start in ["s", "ś", "š"] {
        for vowel in ["a", "á", "ą"] {
            for rest in ["pale", "river", "stone"] {
                list.push(format!("{start}{vowel}{rest}"));
            }
        }
    }
    for i in 0..1024 {
        list.push(format!("庭sparebucket{i:04}"));
    }
    let body = list
        .into_iter()
        .enumerate()
        .map(|(i, text)| Word {
            text,
            position: i as u32,
        })
        .collect();
    let mut bytes = Vec::new();
    build(
        &[Document {
            identity: b"one list".to_vec(),
            name: Vec::new(),
            body,
        }],
        &mut bytes,
        Limits::default(),
    )?;
    let input = CountFar {
        bytes,
        reads: Cell::new(0),
    };
    let p = Piece::open(&input, Limits::default())?;
    let none = BTreeSet::new();
    let cols: [&[char]; 5] = [
        &['s', 'ś', 'š'],
        &['a', 'á', 'ą'],
        &['r', 'ř'],
        &['i', 'í'],
        &['c', 'ć', 'č'],
    ];
    let result = live_spellings_while(
        &[View {
            piece: &p,
            dead: &none,
        }],
        &cols,
        "saric",
        || true,
    )?;
    assert_eq!(result, Some(vec!["sarić".to_string(), "šarić".to_string()]));
    // All these other words sort beyond the entire requested family. The
    // initial binary descent may sample them, but later seeks needn't do so.
    let reads = input.reads.get();
    let ceiling = p.term_count().ilog2() + 1;
    assert!(
        (1..=ceiling).contains(&reads),
        "unrelated region read {reads} times; one binary descent permits {ceiling}"
    );
    Ok(())
}
