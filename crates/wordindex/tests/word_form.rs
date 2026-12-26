//! Word-form contracts, checked through the part's interface.
//! No encoded offsets or magic are assumed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_wordindex::{
    Document, Hit, Limits, Piece, Query, ReadAt, Sink, Totals, View, Word, build, merge, search,
    search_by,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    io,
};
fn limits() -> Limits {
    Limits::default()
}
fn doc(i: usize, name: &str, body: &str) -> Document {
    fn field(s: &str) -> Vec<Word> {
        s.split_whitespace()
            .enumerate()
            .map(|(i, s)| Word {
                text: s.into(),
                position: i as u32,
            })
            .collect()
    }
    Document {
        identity: format!("d{i:08}").into_bytes(),
        name: field(name),
        body: field(body),
    }
}
fn encode(ds: &[Document]) -> Vec<u8> {
    let mut b = vec![];
    build(ds, &mut b, limits()).unwrap();
    b
}
fn q(ws: &[&str], ps: &[&[&str]]) -> Query {
    Query {
        words: ws.iter().map(|s| s.to_string()).collect(),
        phrases: ps
            .iter()
            .map(|p| p.iter().map(|s| s.to_string()).collect())
            .collect(),
    }
}
fn totals(ds: &[&Document]) -> Totals {
    Totals {
        documents: ds.len() as u64,
        field_lengths: [
            ds.iter().map(|d| d.name.len() as u64).sum(),
            ds.iter().map(|d| d.body.len() as u64).sum(),
        ],
    }
}
// Computes statistics once from source documents, then visits EVERY document. No product ranking helpers.
fn exhaustive(ds: &[&Document], q: &Query, limit: usize, reverse: bool) -> Vec<(Vec<u8>, f64)> {
    let mut ws = vec![];
    for w in &q.words {
        if !ws.contains(w) {
            ws.push(w.clone());
        }
    }
    if ds.is_empty() || ws.is_empty() {
        return vec![];
    }
    let n = ds.len() as f64;
    let mut df: BTreeMap<(String, usize), usize> = BTreeMap::new();
    let mut lens = [0usize; 2];
    for d in ds {
        for (f, ts) in [&d.name, &d.body].iter().enumerate() {
            lens[f] += ts.len();
            let seen: BTreeSet<_> = ts.iter().map(|t| &t.text).collect();
            for w in seen {
                *df.entry((w.clone(), f)).or_default() += 1;
            }
        }
    }
    let mut hits = vec![];
    for d in ds {
        let mut value = 0.0;
        let mut matched = false;
        for w in &ws {
            for (f, ts) in [&d.name, &d.body].iter().enumerate() {
                let count = ts.iter().filter(|t| t.text == *w).count();
                if count == 0 {
                    continue;
                }
                matched = true;
                let freq = *df.get(&(w.clone(), f)).unwrap() as f64;
                let idf = (1.0 + (n - freq + 0.5) / (freq + 0.5)).ln();
                value += idf * count as f64
                    / (count as f64 + 1.2 * (0.25 + 0.75 * ts.len() as f64 / (lens[f] as f64 / n)));
            }
        }
        let phrase = q.phrases.iter().all(|p| {
            [&d.name, &d.body].iter().any(|ts| {
                ts.iter().filter(|t| t.text == p[0]).any(|s| {
                    p.iter().enumerate().all(|(j, w)| {
                        s.position
                            .checked_add(j as u32)
                            .is_some_and(|pos| ts.iter().any(|t| t.text == *w && t.position == pos))
                    })
                })
            })
        });
        if matched && phrase {
            hits.push((d.identity.clone(), value));
        }
    }
    hits.sort_by(|a, b| {
        b.1.total_cmp(&a.1).then_with(|| {
            if reverse {
                b.0.cmp(&a.0)
            } else {
                a.0.cmp(&b.0)
            }
        })
    });
    hits.truncate(limit);
    hits
}
fn equal(h: &[Hit], want: &[(Vec<u8>, f64)]) {
    assert_eq!(
        h.iter().map(|h| &h.identity).collect::<Vec<_>>(),
        want.iter().map(|h| &h.0).collect::<Vec<_>>()
    );
    for (a, b) in h.iter().zip(want) {
        assert!((a.score - b.1).abs() < 1e-9, "score {} != {}", a.score, b.1);
    }
}
struct Meter {
    data: Vec<u8>,
    calls: RefCell<Vec<(u64, usize)>>,
}
impl Meter {
    fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            calls: RefCell::new(vec![]),
        }
    }
    fn reset(&self) {
        self.calls.borrow_mut().clear();
    }
    fn stats(&self) -> (u64, u64) {
        let calls = self.calls.borrow();
        let total = calls.iter().map(|c| c.1 as u64).sum();
        let mut spans: Vec<_> = calls.iter().map(|&(s, n)| (s, s + n as u64)).collect();
        spans.sort();
        let (mut end, mut unique) = (0, 0);
        for (s, e) in spans {
            if e > end {
                unique += e - s.max(end);
                end = e;
            }
        }
        (total, total - unique)
    }
}
impl ReadAt for Meter {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }
    fn read_at(&self, p: u64, b: &mut [u8]) -> io::Result<()> {
        self.calls.borrow_mut().push((p, b.len()));
        self.data.read_at(p, b)
    }
}
fn measured(ds: &[Document], query: &Query, limit: usize) -> (Vec<Hit>, u64, u64, u64) {
    let src = Meter::new(encode(ds));
    let p = Piece::open(&src, limits()).unwrap();
    src.reset();
    let dead = BTreeSet::new();
    let hits = search(
        &[View {
            piece: &p,
            dead: &dead,
        }],
        query,
        totals(&ds.iter().collect::<Vec<_>>()),
        limit,
    )
    .unwrap();
    let (read, twice) = src.stats();
    (hits, read, twice, src.len())
}
#[test]
fn w2a_no_phrase_does_not_read_positions() {
    let make = |repeats| {
        (0..512)
            .map(|i| {
                doc(
                    i,
                    "",
                    &(0..repeats)
                        .flat_map(|_| ["alpha", "beta"])
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            })
            .collect::<Vec<_>>()
    };
    let (_, once, _, _) = measured(&make(1), &q(&["alpha", "beta"], &[]), 10);
    let (_, many, _, _) = measured(&make(50), &q(&["alpha", "beta"], &[]), 10);
    println!("W2a once={once} repeated50={many}");
    assert!(
        many * 10 <= once * 11,
        "positions inflated non-phrase reads: {once} -> {many}"
    );
}
#[test]
fn w2b_no_deletions_read_lists_once() {
    let ds: Vec<_> = (0..2048)
        .map(|i| doc(i, "alpha", "alpha beta gamma delta"))
        .collect();
    let (_, read, twice, len) = measured(&ds, &q(&["alpha", "beta", "gamma", "delta"], &[]), 10);
    println!("W2b read={read} reread={twice} piece={len}");
    assert!(read < len, "read {read} >= piece {len}");
    assert!(twice * 10 < read, "reread {twice} of {read}");
}
#[test]
fn w2c_only_competitive_identities_are_read() {
    let ds: Vec<_> = (0..1024)
        .map(|i| {
            let mut d = doc(
                i,
                "",
                &std::iter::repeat_n("alpha", 1024 - i)
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            d.identity.resize(1000, b'x');
            d
        })
        .collect();
    let (hits, read, _, len) = measured(&ds, &q(&["alpha"], &[]), 1);
    // All body lengths/frequencies differ. Best is FIRST, so later IDs cannot enter top 1.
    assert_eq!(hits[0].identity, ds[0].identity);
    println!("W2c read={read} piece={len}");
    assert!(read * 10 < len, "read {read} of {len}");
}
#[test]
fn w3_rare_word_stops_before_common_scan() {
    const N: usize = 100_000;
    // High-scoring rare documents precede other rare documents in identity order; counts/lengths vary.
    let ds: Vec<_> = (0..N)
        .map(|i| {
            let body = format!(
                "alpha beta gamma delta epsilon zeta eta theta {} {}",
                if i % 1000 == 0 { "rare" } else { "padding" },
                std::iter::repeat_n("padding", i % 7)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            doc(i, "", &body)
        })
        .collect();
    let common = q(
        &[
            "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
        ],
        &[],
    );
    let mut rare = common.clone();
    rare.words.push("rare".into());
    let (got, r, _, _) = measured(&ds, &rare, 10);
    let (_, c, _, _) = measured(&ds, &common, 10);
    equal(
        &got,
        &exhaustive(&ds.iter().collect::<Vec<_>>(), &rare, 10, false),
    );
    println!("W3 documents={N} rare-read={r} common-read={c}");
    assert!(r * 2 < c, "rare {r} must be < half common {c}");
}
#[test]
fn w4a_generated_exhaustive_ranking_block_edges_and_ties() {
    for count in [1, 127, 128, 129, 270] {
        let mut ds: Vec<_> = (0..count)
            .map(|i| {
                if i < 24 {
                    doc(i, "alpha beta", "repeat repeat alpha beta")
                } else {
                    doc(
                        i,
                        if i % 3 == 0 { "alpha beta" } else { "beta" },
                        &format!(
                            "{} {}",
                            if i % 4 == 0 {
                                "alpha beta repeat repeat"
                            } else {
                                "beta alpha repeat padding"
                            },
                            std::iter::repeat_n("padding", i % 9)
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                    )
                }
            })
            .collect();
        if count > 24 {
            ds[24] = doc(24, "alpha", "beta");
            ds[25] = doc(25, "", "");
            ds[26] = doc(26, "", "alpha beta");
            ds[27].body.push(Word {
                text: "repeat".into(),
                position: 500,
            });
            ds[27].body.push(Word {
                text: "repeat".into(),
                position: 500,
            });
        }
        let groups: Vec<Vec<_>> = (0..3)
            .map(|p| ds.iter().skip(p).step_by(3).cloned().collect())
            .collect();
        let bs: Vec<_> = groups.iter().map(|g| encode(g)).collect();
        let ps: Vec<_> = bs
            .iter()
            .map(|b| Piece::open(b, limits()).unwrap())
            .collect();
        for removed in [false, true] {
            let marks: Vec<BTreeSet<_>> = ps
                .iter()
                .map(|p| {
                    (0..p.document_count())
                        .filter(|i| removed && i % 13 == 4)
                        .collect()
                })
                .collect();
            let live: Vec<_> = ds
                .iter()
                .filter(|d| {
                    !ps.iter().zip(&marks).any(|(p, m)| {
                        p.find_document(&d.identity)
                            .unwrap()
                            .is_some_and(|i| m.contains(&i))
                    })
                })
                .collect();
            let views: Vec<_> = ps
                .iter()
                .zip(&marks)
                .map(|(piece, dead)| View { piece, dead })
                .collect();
            let mut reversed = views.clone();
            reversed.reverse();
            let qs = [
                q(&["alpha", "beta", "repeat"], &[]),
                q(&["alpha", "alpha", "repeat"], &[]),
                q(&["absent"], &[]),
                Query::default(),
                q(&["alpha", "beta"], &[&["alpha", "beta"]]),
                q(&["repeat"], &[&["repeat", "repeat"]]),
                q(
                    &["alpha", "beta", "repeat"],
                    &[&["alpha", "beta"], &["repeat", "repeat"]],
                ),
            ];
            for vs in [&views, &reversed] {
                for query in &qs {
                    for limit in [0, 1, 10, 23, 500] {
                        for reverse in [false, true] {
                            let got = search_by(vs, query, totals(&live), limit, |a, b| {
                                if reverse { b.cmp(a) } else { a.cmp(b) }
                            })
                            .unwrap();
                            equal(&got, &exhaustive(&live, query, limit, reverse));
                        }
                    }
                }
            }
            let mut merged = vec![];
            merge(&views, &mut merged, limits()).unwrap();
            assert_eq!(
                merged,
                encode(&live.iter().map(|d| (*d).clone()).collect::<Vec<_>>())
            );
            let p = Piece::open(&merged, limits()).unwrap();
            let empty = BTreeSet::new();
            for query in &qs {
                equal(
                    &search(
                        &[View {
                            piece: &p,
                            dead: &empty,
                        }],
                        query,
                        totals(&live),
                        10,
                    )
                    .unwrap(),
                    &exhaustive(&live, query, 10, false),
                );
            }
        }
    }
}
#[test]
fn w4a_best_scores_fail_phrase_and_field_cannot_bridge() {
    let ds = vec![
        doc(0, "alpha", "beta"),
        doc(1, "", "beta alpha"),
        doc(2, "", "alpha beta padding padding padding"),
        doc(3, "repeat repeat", "alpha beta"),
    ];
    let query = q(&["alpha", "beta"], &[&["alpha", "beta"]]);
    let (h, _, _, _) = measured(&ds, &query, 1);
    equal(
        &h,
        &exhaustive(&ds.iter().collect::<Vec<_>>(), &query, 1, false),
    );
    assert_eq!(h[0].identity, ds[3].identity);
}
#[test]
fn w5_replacement_single_rewrite_vanished_word_and_empty_merge() {
    let old = vec![
        doc(0, "gone", "obsolete"),
        doc(1, "", "onlydead"),
        doc(2, "alpha", "beta"),
    ];
    let new = vec![doc(0, "new", "alpha beta"), doc(3, "", "repeat repeat")];
    let a = encode(&old);
    let b = encode(&new);
    let p = Piece::open(&a, limits()).unwrap();
    let r = Piece::open(&b, limits()).unwrap();
    let dead: BTreeSet<_> = [0, 1].into_iter().collect();
    let empty = BTreeSet::new();
    let views = [
        View {
            piece: &p,
            dead: &dead,
        },
        View {
            piece: &r,
            dead: &empty,
        },
    ];
    let live = vec![old[2].clone(), new[0].clone(), new[1].clone()];
    let mut merged = vec![];
    merge(&views, &mut merged, limits()).unwrap();
    assert_eq!(merged, encode(&live));
    for marks in [&empty, &dead] {
        let mut out = vec![];
        merge(
            &[View {
                piece: &p,
                dead: marks,
            }],
            &mut out,
            limits(),
        )
        .unwrap();
        let live: Vec<_> = old
            .iter()
            .enumerate()
            .filter(|(i, _)| !marks.contains(&(*i as u32)))
            .map(|(_, d)| d.clone())
            .collect();
        assert_eq!(out, encode(&live));
    }
    let all = (0..p.document_count()).collect::<BTreeSet<_>>();
    let mut out = vec![];
    merge(
        &[View {
            piece: &p,
            dead: &all,
        }],
        &mut out,
        limits(),
    )
    .unwrap();
    assert_eq!(out, encode(&[]));
    let query = q(&["alpha", "beta", "onlydead", "obsolete", "repeat"], &[]);
    equal(
        &search(&views, &query, totals(&live.iter().collect::<Vec<_>>()), 10).unwrap(),
        &exhaustive(&live.iter().collect::<Vec<_>>(), &query, 10, false),
    );
}
#[test]
fn w6_every_byte_change_and_truncation_is_full_check_error() {
    let original = encode(&[
        doc(0, "alpha alpha", "beta gamma alpha"),
        doc(1, "", "alpha beta"),
    ]);
    for cut in 0..original.len() {
        let b = original[..cut].to_vec();
        assert!(
            Piece::open(&b, limits()).and_then(|p| p.check()).is_err(),
            "truncation {cut}"
        );
    }
    for i in 0..original.len() {
        for value in 0u8..=255 {
            if value == original[i] {
                continue;
            }
            let mut b = original.clone();
            b[i] = value;
            assert!(
                Piece::open(&b, limits()).and_then(|p| p.check()).is_err(),
                "byte {i} changed to {value}"
            );
        }
    }
    // Search/merge need not detect unread bytes; any detected damage must be Result::Err, never unwind.
    for i in 0..original.len() {
        let mut b = original.clone();
        b[i] ^= 1;
        let outcome = std::panic::catch_unwind(|| {
            if let Ok(p) = Piece::open(&b, limits()) {
                let e = BTreeSet::new();
                let v = [View {
                    piece: &p,
                    dead: &e,
                }];
                let _ = search(
                    &v,
                    &q(&["alpha", "beta", "gamma"], &[]),
                    Totals {
                        documents: 2,
                        field_lengths: [2, 5],
                    },
                    10,
                );
                let _ = merge(&v, &mut vec![], limits());
            }
        });
        assert!(outcome.is_ok(), "panic at damaged byte {i}");
    }
}
struct FailingRead {
    data: Vec<u8>,
    at: Cell<usize>,
    fail: usize,
}
impl ReadAt for FailingRead {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }
    fn read_at(&self, p: u64, b: &mut [u8]) -> io::Result<()> {
        let k = self.at.get();
        self.at.set(k + 1);
        if k == self.fail {
            if !b.is_empty() {
                b[0] = 123;
            }
            return Err(io::Error::other("injected partial read"));
        }
        self.data.read_at(p, b)
    }
}
struct FailingWrite {
    at: usize,
    fail: usize,
    data: Vec<u8>,
}
impl Sink for FailingWrite {
    fn write(&mut self, b: &[u8]) -> io::Result<()> {
        let k = self.at;
        self.at += 1;
        if k == self.fail {
            self.data.extend_from_slice(&b[..b.len() / 2]);
            Err(io::Error::other("injected partial write"))
        } else {
            self.data.extend_from_slice(b);
            Ok(())
        }
    }
}
#[test]
fn w6_partial_io_errors_propagate_at_every_operation() {
    let ds = vec![doc(0, "alpha beta", "beta alpha alpha"), doc(1, "", "beta")];
    let b = encode(&ds);
    let empty = BTreeSet::new();
    let t = totals(&ds.iter().collect::<Vec<_>>());
    let query = q(&["alpha", "beta"], &[&["beta", "alpha"]]);
    for mode in 0..3 {
        let good = FailingRead {
            data: b.clone(),
            at: Cell::new(0),
            fail: usize::MAX,
        };
        let op = |src: &FailingRead| -> jsr_wordindex::Result<()> {
            let p = Piece::open(src, limits())?;
            let v = [View {
                piece: &p,
                dead: &empty,
            }];
            match mode {
                0 => p.check(),
                1 => search(&v, &query, t, 10).map(|_| ()),
                _ => merge(&v, &mut vec![], limits()),
            }
        };
        op(&good).unwrap();
        for fail in 0..good.at.get() {
            let src = FailingRead {
                data: b.clone(),
                at: Cell::new(0),
                fail,
            };
            let e = op(&src).unwrap_err();
            assert!(e.to_string().contains("injected partial read"), "{e}");
        }
    }
    let p = Piece::open(&b, limits()).unwrap();
    for merging in [false, true] {
        let op = |sink: &mut FailingWrite| {
            if merging {
                merge(
                    &[View {
                        piece: &p,
                        dead: &empty,
                    }],
                    sink,
                    limits(),
                )
            } else {
                build(&ds, sink, limits())
            }
        };
        let mut good = FailingWrite {
            at: 0,
            fail: usize::MAX,
            data: vec![],
        };
        op(&mut good).unwrap();
        for fail in 0..good.at {
            let mut sink = FailingWrite {
                at: 0,
                fail,
                data: vec![],
            };
            let e = op(&mut sink).unwrap_err();
            assert!(e.to_string().contains("injected partial write"), "{e}");
        }
    }
}
#[test]
fn w6_bounds_and_opening_constant_reads() {
    let mut opens = vec![];
    for n in [1, 129, 2048] {
        let ds: Vec<_> = (0..n)
            .map(|i| doc(i, &format!("alpha unique{i:08}"), "beta gamma"))
            .collect();
        let src = Meter::new(encode(&ds));
        let p = Piece::open(&src, limits()).unwrap();
        opens.push(src.stats().0);
        p.check().unwrap();
    }
    assert!(
        opens.iter().all(|n| *n == opens[0]),
        "opening grows: {opens:?}"
    );
    let ds = [doc(0, "alpha alpha", "beta beta")];
    let b = encode(&ds);
    for kind in 0..7 {
        let mut l = limits();
        match kind {
            0 => l.documents = 0,
            1 => l.terms = 0,
            2 => l.identity_bytes = 0,
            3 => l.field_words = 1,
            4 => l.word_bytes = 0,
            5 => l.piece_bytes = b.len() as u64 - 1,
            _ => l.io_bytes = 0,
        };
        assert!(build(&ds, &mut vec![], l).is_err());
        assert!(Piece::open(&b, l).and_then(|p| p.check()).is_err());
    }
}

#[test]
fn w6_damage_actually_read_by_search_or_merge_is_an_error() {
    let docs = [
        doc(0, "alpha alpha", "beta gamma alpha"),
        doc(1, "", "alpha beta"),
    ];
    let original = encode(&docs);
    let live: Vec<_> = docs.iter().collect();
    let query = q(&["alpha", "beta", "gamma"], &[&["alpha", "beta"]]);
    for merging in [false, true] {
        let mut encountered = 0;
        for position in 0..original.len() {
            let mut data = original.clone();
            data[position] ^= 1;
            let source = Meter::new(data);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let p = Piece::open(&source, limits())?;
                let dead = BTreeSet::new();
                let views = [View {
                    piece: &p,
                    dead: &dead,
                }];
                if merging {
                    merge(&views, &mut vec![], limits())
                } else {
                    search(&views, &query, totals(&live), 10).map(|_| ())
                }
            }));
            assert!(result.is_ok(), "panic at {position}, merge={merging}");
            let touched = source.calls.borrow().iter().any(|(start, length)| {
                position as u64 >= *start && (position as u64 - *start) < *length as u64
            });
            if touched {
                encountered += 1;
                assert!(
                    result.unwrap().is_err(),
                    "accepted damage actually read at {position}, merge={merging}"
                );
            }
        }
        assert!(encountered > 0);
        println!("W6 damaged bytes encountered={encountered}, merge={merging}");
    }
}
