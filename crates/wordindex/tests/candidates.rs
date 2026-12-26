//! Only a complete, unambiguous intersection with live postings can suggest a word.
use jsr_wordindex::{
    Document, Limits, Marks, Piece, Result, View, Word, build, document_frequencies,
    live_word_presence, unique_live_candidate,
};
use std::cell::Cell;
use std::collections::BTreeSet;

fn piece(words: &[&str]) -> Result<Vec<u8>> {
    let docs: Vec<_> = (0u8..)
        .zip(words)
        .map(|(i, word)| Document {
            identity: vec![i],
            name: Vec::new(),
            body: vec![Word {
                text: (*word).to_owned(),
                position: 0,
            }],
        })
        .collect();
    let mut bytes = Vec::new();
    build(&docs, &mut bytes, Limits::default())?;
    Ok(bytes)
}

struct CountMarks {
    dead: BTreeSet<u32>,
    looked: Cell<usize>,
}
impl Marks for CountMarks {
    fn contains(&self, document: u32) -> Result<bool> {
        self.looked.set(1 + self.looked.get());
        Ok(self.dead.contains(&document))
    }
    fn count(&self) -> u64 {
        self.dead.len() as u64
    }
    fn outside(&self, documents: u32) -> Result<bool> {
        Ok(self.dead.last().is_some_and(|&last| last >= documents))
    }
}

#[test]
fn a_live_candidate_is_proved_without_counting_every_posting() -> Result<()> {
    let bytes = piece(&["clamps", "clumps", "clumps", "other"])?;
    let p = Piece::open(&bytes, Limits::default())?;
    let marks = CountMarks {
        dead: BTreeSet::from([0]),
        looked: Cell::new(0),
    };
    let view = View {
        piece: &p,
        dead: &marks,
    };
    assert_eq!(
        unique_live_candidate(&[view], &["clamps", "clumps"], &mut 100)?,
        Some("clumps")
    );
    // The only "clamps" posting is dead. Two "clumps" postings and one
    // removed document already prove liveness without scanning either one.
    assert_eq!(marks.looked.get(), 1);
    Ok(())
}

#[test]
fn incomplete_and_cross_piece_ambiguity_do_not_suggest() -> Result<()> {
    let first = piece(&["clamps", "clumps"])?;
    let second = piece(&["clamps", "other"])?;
    let a = Piece::open(&first, Limits::default())?;
    let b = Piece::open(&second, Limits::default())?;
    let gone = BTreeSet::from([0]);
    let none = BTreeSet::new();
    let first = View {
        piece: &a,
        dead: &gone,
    };
    let second = View {
        piece: &b,
        dead: &none,
    };
    let wanted = ["clamps", "clumps"];
    assert_eq!(unique_live_candidate(&[first], &wanted, &mut 1)?, None);
    assert_eq!(
        unique_live_candidate(&[first], &wanted, &mut 100)?,
        Some("clumps")
    );
    assert_eq!(
        unique_live_candidate(&[first, second], &wanted, &mut 100)?,
        None
    );
    assert_eq!(
        unique_live_candidate(&[second, second], &wanted, &mut 100)?,
        Some("clamps")
    );
    Ok(())
}

#[test]
fn membership_is_the_same_as_a_positive_frequency() -> Result<()> {
    let first = piece(&["clamps", "clumps", "ocean"])?;
    let second = piece(&["clumps", "cedar"])?;
    let a = Piece::open(&first, Limits::default())?;
    let b = Piece::open(&second, Limits::default())?;
    let gone = BTreeSet::from([0, 1]);
    let none = BTreeSet::new();
    let views = [
        View {
            piece: &a,
            dead: &gone,
        },
        View {
            piece: &b,
            dead: &none,
        },
    ];
    let words = ["clumps", "clamps", "cedar", "ocean", "clumps", "missing"];
    let frequencies = document_frequencies(&views, &words)?;
    let expected: Vec<_> = frequencies
        .into_iter()
        .map(|[a, b]| a > 0 || b > 0)
        .collect();
    assert_eq!(live_word_presence(&views, &words)?, expected);
    assert_eq!(expected, [true, false, true, true, true, false]);
    Ok(())
}
