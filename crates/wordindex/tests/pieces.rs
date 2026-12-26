#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_wordindex::{
    Document, Hit, Limits, Piece, Query, ReadAt, Sink, Totals, View, Word, build, merge, search,
};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::io;

fn limits() -> Limits {
    Limits {
        io_bytes: 7,
        ..Limits::default()
    }
}
fn words(text: &str) -> Vec<Word> {
    text.split_whitespace()
        .enumerate()
        .map(|(i, word)| Word {
            text: word.into(),
            position: i as u32,
        })
        .collect()
}
fn document(id: &[u8], name: &str, body: &str) -> Document {
    Document {
        identity: id.to_vec(),
        name: words(name),
        body: words(body),
    }
}
fn bytes(docs: &[Document]) -> Vec<u8> {
    let mut out = Vec::new();
    build(docs, &mut out, limits()).unwrap();
    out
}
fn totals(docs: &[&Document]) -> Totals {
    Totals {
        documents: docs.len() as u64,
        field_lengths: [
            docs.iter().map(|d| d.name.len() as u64).sum(),
            docs.iter().map(|d| d.body.len() as u64).sum(),
        ],
    }
}
fn query(words: &[&str], phrases: &[&[&str]]) -> Query {
    Query {
        words: words.iter().map(|s| s.to_string()).collect(),
        phrases: phrases
            .iter()
            .map(|p| p.iter().map(|s| s.to_string()).collect())
            .collect(),
    }
}

// Plain computation from original documents, independently of pieces and their scoring code.
fn reference(docs: &[&Document], q: &Query, limit: usize) -> Vec<(Vec<u8>, f64)> {
    if docs.is_empty() || q.words.is_empty() {
        return Vec::new();
    }
    let fields = |d: &Document, f: usize| {
        if f == 0 {
            d.name.clone()
        } else {
            d.body.clone()
        }
    };
    let averages: Vec<f64> = (0..2)
        .map(|f| docs.iter().map(|d| fields(d, f).len()).sum::<usize>() as f64 / docs.len() as f64)
        .collect();
    let mut unique = Vec::new();
    for w in &q.words {
        if !unique.contains(w) {
            unique.push(w.clone());
        }
    }
    let mut hits = Vec::new();
    for doc in docs {
        let mut value = 0.0;
        let mut matched = false;
        for word in &unique {
            for (field, average) in averages.iter().enumerate() {
                let tokens = fields(doc, field);
                let frequency = tokens.iter().filter(|t| t.text == *word).count();
                if frequency == 0 {
                    continue;
                }
                matched = true;
                let df = docs
                    .iter()
                    .filter(|d| fields(d, field).iter().any(|t| t.text == *word))
                    .count();
                let n = docs.len() as f64;
                let idf = (1.0 + (n - df as f64 + 0.5) / (df as f64 + 0.5)).ln();
                let norm = if *average == 0.0 {
                    0.0
                } else {
                    tokens.len() as f64 / average
                };
                let frequency = frequency as f64;
                value += idf * frequency / (frequency + 1.2 * (1.0 - 0.75 + 0.75 * norm));
            }
        }
        let phrase_ok = q.phrases.iter().all(|phrase| {
            (0..2).any(|field| {
                let tokens = fields(doc, field);
                tokens.iter().filter(|t| t.text == phrase[0]).any(|start| {
                    phrase.iter().enumerate().all(|(offset, word)| {
                        start
                            .position
                            .checked_add(offset as u32)
                            .is_some_and(|pos| {
                                tokens.iter().any(|t| t.text == *word && t.position == pos)
                            })
                    })
                })
            })
        });
        if matched && phrase_ok {
            hits.push((doc.identity.clone(), value));
        }
    }
    hits.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    hits.truncate(limit);
    hits
}
fn compare(got: &[Hit], want: &[(Vec<u8>, f64)]) {
    assert_eq!(
        got.iter().map(|h| &h.identity).collect::<Vec<_>>(),
        want.iter().map(|h| &h.0).collect::<Vec<_>>()
    );
    for (a, b) in got.iter().zip(want) {
        assert!((a.score - b.1).abs() <= 1e-9, "{} != {}", a.score, b.1);
    }
}
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
    *state >> 32
}
fn generated(seed: u64) -> Vec<Document> {
    let mut state = seed;
    let alphabet = ["a", "b", "c", "d", "repeat", "é", "rare"];
    let mut docs = vec![
        document(b"same-a", "a b", "repeat repeat a b"),
        document(b"same-b", "a b", "repeat repeat a b"),
        document(&[255], "", ""),
        document(&[128], "a b", ""),
    ];
    for id in 0..30 {
        let mut field = || {
            let count = random(&mut state) % 15;
            (0..count)
                .map(|pos| Word {
                    text: alphabet[(random(&mut state) % alphabet.len() as u64) as usize]
                        .to_string(),
                    position: pos as u32 * 2 + (random(&mut state) % 2) as u32,
                })
                .collect()
        };
        docs.push(Document {
            identity: format!("{seed:02}/{id:03}").into_bytes(),
            name: field(),
            body: field(),
        });
    }
    docs
}
fn queries() -> Vec<Query> {
    vec![
        query(&["a", "b", "repeat"], &[]),
        query(&["a", "b"], &[&["a", "b"]]),
        query(&["repeat"], &[&["repeat", "repeat"]]),
        query(&["é", "rare", "a", "a"], &[]),
        query(&["not-there"], &[]),
        Query::default(),
    ]
}

#[test]
fn x1_generated_ranking_matches_independent_computation() {
    for seed in 0..12 {
        let docs = generated(seed);
        let groups: Vec<Vec<Document>> = (0..3)
            .map(|part| docs.iter().skip(part).step_by(3).cloned().collect())
            .collect();
        let encoded: Vec<_> = groups.iter().map(|g| bytes(g)).collect();
        let pieces: Vec<_> = encoded
            .iter()
            .map(|b| Piece::open(b, limits()).unwrap())
            .collect();
        let dead: Vec<_> = pieces
            .iter()
            .map(|p| {
                (0..p.document_count())
                    .filter(|id| id % 5 == 2)
                    .collect::<BTreeSet<_>>()
            })
            .collect();
        let views: Vec<_> = pieces
            .iter()
            .zip(&dead)
            .map(|(piece, dead)| View { piece, dead })
            .collect();
        let live: Vec<_> = docs
            .iter()
            .filter(|d| {
                !pieces.iter().zip(&dead).any(|(p, dead)| {
                    p.find_document(&d.identity)
                        .unwrap()
                        .is_some_and(|id| dead.contains(&id))
                })
            })
            .collect();
        for piece in &pieces {
            piece.check().unwrap();
        }
        for q in queries() {
            for count in [1, 10, 100] {
                let got = search(&views, &q, totals(&live), count).unwrap();
                compare(&got, &reference(&live, &q, count));
                for hit in got {
                    assert_eq!(
                        pieces[hit.piece].document(hit.document).unwrap().identity,
                        hit.identity
                    );
                }
            }
        }
    }
}

#[test]
fn x2_replacements_deletions_and_merge_equal_fresh_live_piece() {
    let old = vec![
        document(b"a", "stale", "old old"),
        document(b"b", "a b", "repeat repeat"),
        document(b"gone", "a a", "old"),
    ];
    let new = vec![
        document(b"a", "a b", "new new"),
        document(b"z", "a b", "repeat repeat"),
    ];
    let b1 = bytes(&old);
    let b2 = bytes(&new);
    let p1 = Piece::open(&b1, limits()).unwrap();
    let p2 = Piece::open(&b2, limits()).unwrap();
    let dead: BTreeSet<u32> = [
        p1.find_document(b"a").unwrap().unwrap(),
        p1.find_document(b"gone").unwrap().unwrap(),
    ]
    .into_iter()
    .collect();
    let empty = BTreeSet::new();
    let views = [
        View {
            piece: &p1,
            dead: &dead,
        },
        View {
            piece: &p2,
            dead: &empty,
        },
    ];
    let live = vec![&old[1], &new[0], &new[1]];
    let mut merged = Vec::new();
    merge(&views, &mut merged, limits()).unwrap();
    let fresh = bytes(&live.iter().map(|d| (*d).clone()).collect::<Vec<_>>());
    assert_eq!(merged, fresh);
    let p = Piece::open(&merged, limits()).unwrap();
    p.check().unwrap();
    let merged_view = [View {
        piece: &p,
        dead: &empty,
    }];
    for q in queries()
        .into_iter()
        .chain([query(&["old", "stale"], &[]), query(&["new"], &[])])
    {
        compare(
            &search(&views, &q, totals(&live), 10).unwrap(),
            &reference(&live, &q, 10),
        );
        compare(
            &search(&merged_view, &q, totals(&live), 10).unwrap(),
            &reference(&live, &q, 10),
        );
    }
    let all_dead: BTreeSet<u32> = (0..p.document_count()).collect();
    let mut empty_piece = Vec::new();
    merge(
        &[View {
            piece: &p,
            dead: &all_dead,
        }],
        &mut empty_piece,
        limits(),
    )
    .unwrap();
    assert_eq!(empty_piece, bytes(&[]));
    assert_eq!(p.find_document(b"absent").unwrap(), None);
    assert!(
        merge(
            &[
                View {
                    piece: &p2,
                    dead: &empty
                },
                View {
                    piece: &p2,
                    dead: &empty
                }
            ],
            &mut Vec::new(),
            limits()
        )
        .is_err()
    );
}

struct Counted {
    bytes: Vec<u8>,
    read: Cell<u64>,
    max_request: Cell<usize>,
}
impl Counted {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            read: Cell::new(0),
            max_request: Cell::new(0),
        }
    }
}
impl ReadAt for Counted {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn read_at(&self, position: u64, out: &mut [u8]) -> io::Result<()> {
        self.read.set(self.read.get() + out.len() as u64);
        self.max_request.set(self.max_request.get().max(out.len()));
        self.bytes.read_at(position, out)
    }
}
struct Sequential {
    expected: Vec<u8>,
    at: usize,
    max_write: usize,
}
impl Sink for Sequential {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        assert_eq!(
            self.expected.get(self.at..self.at + bytes.len()),
            Some(bytes)
        );
        self.at += bytes.len();
        self.max_write = self.max_write.max(bytes.len());
        Ok(())
    }
}
#[test]
fn x3_open_and_sparse_search_read_only_needed_bytes_and_merge_streams() {
    let docs: Vec<_> = (0..300)
        .map(|id| {
            let mut d = document(
                format!("{id:06}").as_bytes(),
                "",
                if id == 9 || id == 211 { "needle" } else { "" },
            );
            d.body.extend((0..12).map(|w| Word {
                text: format!("unique{id:06}-{w:02}"),
                position: w + 2,
            }));
            d
        })
        .collect();
    let encoded = bytes(&docs);
    let mut build_sink = Sequential {
        expected: encoded.clone(),
        at: 0,
        max_write: 0,
    };
    build(&docs, &mut build_sink, limits()).unwrap();
    assert_eq!(build_sink.at, encoded.len());
    assert!(build_sink.max_write <= 7);
    let source = Counted::new(encoded);
    let p = Piece::open(&source, limits()).unwrap();
    assert_eq!(source.read.get(), 36);
    let dead = BTreeSet::new();
    let view = [View {
        piece: &p,
        dead: &dead,
    }];
    let live = docs.iter().collect::<Vec<_>>();
    let hits = search(&view, &query(&["needle"], &[]), totals(&live), 10).unwrap();
    assert_eq!(hits.len(), 2);
    assert!(
        source.read.get() < source.len() / 20,
        "read {} of {}",
        source.read.get(),
        source.len()
    );
    assert!(source.max_request.get() <= 7);
    source.read.set(0);
    let mut sink = Sequential {
        expected: source.bytes.clone(),
        at: 0,
        max_write: 0,
    };
    merge(&view, &mut sink, limits()).unwrap();
    assert_eq!(sink.at, source.bytes.len());
    assert!(sink.max_write <= 7);
    assert!(
        source.read.get() < source.len() * 5,
        "merge read {} of {}",
        source.read.get(),
        source.len()
    );
}

#[test]
fn x4_damage_and_every_truncation_are_errors() {
    let original = bytes(&[
        document(b"one", "a a", "b c a"),
        document(&[255], "", "a b"),
    ]);
    for cut in 0..original.len() {
        let b = original[..cut].to_vec();
        assert!(
            Piece::open(&b, limits()).and_then(|p| p.check()).is_err(),
            "accepted truncation at {cut}"
        );
    }
    for position in 0..original.len() {
        let mut b = original.clone();
        b[position] ^= 1;
        assert!(
            Piece::open(&b, limits()).and_then(|p| p.check()).is_err(),
            "accepted changed byte at {position}"
        );
    }
    // Hostile allocation counts with invalid checksums must be rejected before allocating.
    let mut b = original.clone();
    b[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    let p = Piece::open(&b, limits()).unwrap();
    assert!(p.document(0).is_err());
    let mut tighter = limits();
    tighter.piece_bytes = original.len() as u64 - 1;
    assert!(Piece::open(&original, tighter).is_err());
    tighter = limits();
    tighter.documents = 1;
    assert!(Piece::open(&original, tighter).is_err());
    tighter = limits();
    tighter.terms = 1;
    assert!(Piece::open(&original, tighter).is_err());
    tighter = limits();
    tighter.identity_bytes = 0;
    assert!(
        Piece::open(&original, tighter)
            .unwrap()
            .document(0)
            .is_err()
    );
    tighter = limits();
    tighter.word_bytes = 0;
    assert!(Piece::open(&original, tighter).unwrap().check().is_err());
    tighter = limits();
    tighter.field_words = 1;
    assert!(Piece::open(&original, tighter).unwrap().check().is_err());
    tighter = limits();
    tighter.io_bytes = 0;
    assert!(Piece::open(&original, tighter).is_err());
}

#[test]
fn input_errors_empty_pieces_and_position_overflow() {
    let duplicate = vec![document(b"id", "a", ""), document(b"id", "b", "")];
    assert!(build(&duplicate, &mut Vec::new(), limits()).is_err());
    let mut d = document(b"id", "a", "b");
    d.name[0].position = u32::MAX;
    d.name.push(Word {
        text: "b".into(),
        position: 0,
    });
    let b = bytes(&[d]);
    let p = Piece::open(&b, limits()).unwrap();
    let dead = BTreeSet::new();
    let views = [View {
        piece: &p,
        dead: &dead,
    }];
    assert!(
        search(
            &views,
            &query(&["a", "b"], &[&["a", "b"]]),
            Totals {
                documents: 1,
                field_lengths: [2, 1]
            },
            10
        )
        .unwrap()
        .is_empty()
    );
    assert!(search(&views, &query(&["a"], &[]), Totals::default(), 10).is_err());
    assert!(
        search(
            &views,
            &query(&["a"], &[&["a", "b"]]),
            Totals {
                documents: 1,
                field_lengths: [2, 1]
            },
            10
        )
        .is_err()
    );
    let bad_dead: BTreeSet<u32> = [1].into_iter().collect();
    assert!(
        merge(
            &[View {
                piece: &p,
                dead: &bad_dead
            }],
            &mut Vec::new(),
            limits()
        )
        .is_err()
    );
    let empty_bytes = bytes(&[]);
    let empty = Piece::open(&empty_bytes, limits()).unwrap();
    empty.check().unwrap();
    assert!(
        search(
            &[View {
                piece: &empty,
                dead: &dead
            }],
            &Query::default(),
            Totals::default(),
            10
        )
        .unwrap()
        .is_empty()
    );
    assert!(empty.document(0).is_err());
}

struct Broken;
impl Sink for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::StorageFull, "test sink full"))
    }
}
impl ReadAt for Broken {
    fn len(&self) -> u64 {
        100
    }
    fn read_at(&self, _: u64, _: &mut [u8]) -> io::Result<()> {
        Err(io::Error::other("test source failed"))
    }
}
#[test]
fn interface_errors_propagate() {
    assert!(
        build(&[], &mut Broken, limits())
            .unwrap_err()
            .to_string()
            .contains("test sink full")
    );
    assert!(
        Piece::open(&Broken, limits())
            .err()
            .unwrap()
            .to_string()
            .contains("test source failed")
    );
}

#[test]
fn slice_source_and_exact_lengths_include_gaps_and_duplicates() {
    let mut d = document(b"id", "a a b", "");
    d.name[0].position = 20;
    d.name[1].position = 20;
    d.name[2].position = 21;
    let encoded = bytes(&[d]);
    let slice = encoded.as_slice();
    let piece = Piece::open(&slice, limits()).unwrap();
    piece.check().unwrap();
    assert_eq!(piece.document(0).unwrap().lengths, [3, 0]);
}

// Independent bit-by-bit CRC-32, rather than the product's table implementation.
#[test]
fn independent_crc32_checks_every_piece_frame_and_directory() {
    fn crc(bytes: &[u8]) -> u32 {
        let mut value = !0u32;
        for byte in bytes {
            value ^= u32::from(*byte);
            for _ in 0..8 {
                value = (value >> 1) ^ (0xedb8_8320u32 & 0u32.wrapping_sub(value & 1));
            }
        }
        !value
    }
    fn checked(frame: &[u8]) {
        let end = frame.len() - 4;
        assert_eq!(
            crc(&frame[..end]),
            u32::from_le_bytes(frame[end..].try_into().unwrap())
        );
    }
    fn n(bytes: &[u8]) -> usize {
        u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize
    }
    fn wide(bytes: &[u8]) -> usize {
        u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize
    }
    fn variable(bytes: &[u8], at: &mut usize) -> u32 {
        let mut value = 0;
        for shift in (0..35).step_by(7) {
            let b = bytes[*at];
            *at += 1;
            assert!(shift != 28 || b <= 15);
            value |= u32::from(b & 127) << shift;
            if b < 128 {
                assert!(shift == 0 || b != 0);
                return value;
            }
        }
        panic!("unterminated integer");
    }
    let mut fixtures = vec![vec![]];
    for count in [1, 127, 128, 129] {
        fixtures.push(
            (0..count)
                .map(|id| {
                    let mut d = document(
                        format!("{id:04}").as_bytes(),
                        "alpha alpha",
                        "beta alpha beta",
                    );
                    // Empty name/text lists, repeated positions and gaps, including u32::MAX.
                    d.name[0].position = 20;
                    d.name[1].position = 20;
                    d.body[0].position = 5;
                    d.body[1].position = 91;
                    d.body[2].position = u32::MAX;
                    d
                })
                .collect(),
        );
        fixtures.push(
            (0..count)
                .map(|id| document(format!("{id:04}").as_bytes(), "", "alpha"))
                .collect(),
        );
    }
    for mut docs in fixtures {
        let data = bytes(&docs);
        docs.sort_by(|a, b| a.identity.cmp(&b.identity));
        assert_eq!(&data[..8], b"JSRWI003");
        let footer = &data[data.len() - 28..];
        checked(footer);
        let dt = wide(footer);
        let wt = wide(&footer[8..]);
        let (nd, nw) = (n(&footer[16..]), n(&footer[20..]));
        assert_eq!(nd, docs.len());
        let lengths_start = dt - 8 * nd - 4 * nd.div_ceil(128);
        let mut lengths_at = lengths_start;
        for run in docs.chunks(128) {
            let end = lengths_at + run.len() * 8 + 4;
            checked(&data[lengths_at..end]);
            for (i, doc) in run.iter().enumerate() {
                assert_eq!(n(&data[lengths_at + i * 8..]), doc.name.len());
                assert_eq!(n(&data[lengths_at + i * 8 + 4..]), doc.body.len());
            }
            lengths_at = end;
        }
        assert_eq!(lengths_at, dt);
        let mut expected = std::collections::BTreeMap::<
            String,
            std::collections::BTreeMap<u32, [Vec<u32>; 2]>,
        >::new();
        for (id, doc) in docs.iter().enumerate() {
            for (field, tokens) in [&doc.name, &doc.body].into_iter().enumerate() {
                for token in tokens {
                    expected
                        .entry(token.text.clone())
                        .or_default()
                        .entry(id as u32)
                        .or_default()[field]
                        .push(token.position);
                }
            }
        }
        for postings in expected.values_mut() {
            for positions in postings.values_mut() {
                for field in positions {
                    field.sort_unstable();
                }
            }
        }
        assert_eq!(nw, expected.len());
        let mut previous_end = 8;
        for (table, count, identities) in [(dt, nd, true), (wt, nw, false)] {
            for (id, slot) in data[table..table + 20 * count]
                .as_chunks::<20>()
                .0
                .iter()
                .enumerate()
            {
                checked(slot);
                let (start, end) = (wide(slot), wide(&slot[8..]));
                assert_eq!(start, previous_end);
                previous_end = end;
                let record = &data[start..end];
                if identities {
                    checked(record);
                    assert_eq!(record.len(), n(record) + 8);
                    assert_eq!(&record[4..record.len() - 4], docs[id].identity);
                    continue;
                }
                let word_size = n(record);
                let header_end = start + word_size + 8;
                checked(&data[start..header_end]);
                let word = std::str::from_utf8(&data[start + 4..header_end - 4]).unwrap();
                assert_eq!(word, expected.keys().nth(id).unwrap());
                let descriptor = &data[end - 60..end];
                checked(descriptor);
                let mut list_start = header_end;
                let mut decoded = std::collections::BTreeMap::<u32, [Vec<u32>; 2]>::new();
                for field in 0..2 {
                    let desc = &descriptor[field * 28..field * 28 + 28];
                    let count = n(desc);
                    let (ds, ps, dir) = (wide(&desc[4..]), wide(&desc[12..]), wide(&desc[20..]));
                    assert_eq!(ds, list_start);
                    let list_end = if field == 0 {
                        wide(&descriptor[32..])
                    } else {
                        end - 60
                    };
                    assert_eq!(dir + count.div_ceil(128) * 24, list_end);
                    let (mut docs_at, mut pos_at) = (ds, ps);
                    let mut last = None;
                    for (block, entry) in data[dir..list_end].as_chunks::<24>().0.iter().enumerate()
                    {
                        checked(entry);
                        let (docs_end, pos_end) = (wide(&entry[4..]), wide(&entry[12..]));
                        checked(&data[docs_at..docs_end]);
                        checked(&data[pos_at..pos_end]);
                        let (mut dc, mut pc, mut doc) = (docs_at, pos_at, 0u32);
                        for i in 0..(count - block * 128).min(128) {
                            let delta = variable(&data[..docs_end - 4], &mut dc);
                            assert!(i == 0 || delta > 0);
                            doc = doc.checked_add(delta).unwrap();
                            assert!(last.is_none_or(|p| p < doc));
                            assert!((doc as usize) < nd);
                            last = Some(doc);
                            let occurrences = variable(&data[..docs_end - 4], &mut dc);
                            assert!(occurrences > 0);
                            let positions = &mut decoded.entry(doc).or_default()[field];
                            let mut pos = 0u32;
                            for _ in 0..occurrences {
                                pos = pos
                                    .checked_add(variable(&data[..pos_end - 4], &mut pc))
                                    .unwrap();
                                positions.push(pos);
                            }
                        }
                        assert_eq!(dc, docs_end - 4);
                        assert_eq!(pc, pos_end - 4);
                        assert_eq!(last, Some(n(entry) as u32));
                        docs_at = docs_end;
                        pos_at = pos_end;
                    }
                    assert_eq!(docs_at, ps);
                    assert_eq!(pos_at, dir);
                    assert_eq!(
                        count,
                        expected[word]
                            .values()
                            .filter(|p| !p[field].is_empty())
                            .count()
                    );
                    list_start = list_end;
                }
                assert_eq!(&decoded, &expected[word]);
                assert_eq!(list_start, end - 60);
            }
        }
        assert_eq!(previous_end, lengths_start);
        assert_eq!(dt + nd * 20, wt);
        assert_eq!(wt + nw * 20, data.len() - 28);
    }
}

#[test]
fn document_frequencies_count_only_live_documents_per_field() {
    let first = bytes(&[
        document(b"a", "name shared", "body shared shared"),
        document(b"b", "body", "gone shared"),
        document(b"c", "", ""),
    ]);
    let second = bytes(&[document(b"b", "name", "body")]);
    let p = Piece::open(&first, limits()).unwrap();
    let q = Piece::open(&second, limits()).unwrap();
    let dead = BTreeSet::from([1]);
    let empty = BTreeSet::new();
    let words = ["shared", "body", "name", "gone", "missing", "shared"];
    assert_eq!(
        jsr_wordindex::document_frequencies(
            &[View {
                piece: &p,
                dead: &empty
            }],
            &words
        )
        .unwrap(),
        [[1, 2], [1, 1], [1, 0], [0, 1], [0, 0], [1, 2]]
    );
    let views = [
        View {
            piece: &p,
            dead: &dead,
        },
        View {
            piece: &q,
            dead: &empty,
        },
    ];
    assert_eq!(
        jsr_wordindex::document_frequencies(&views, &words).unwrap(),
        [[1, 1], [0, 2], [2, 0], [0, 0], [0, 0], [1, 1]]
    );
    let all = BTreeSet::from([0, 1, 2]);
    assert_eq!(
        jsr_wordindex::document_frequencies(
            &[View {
                piece: &p,
                dead: &all
            }],
            &words
        )
        .unwrap(),
        [[0, 0]; 6]
    );
}
