//! Word-start suggestions use an ordered vocabulary, never document scans.
use jsr_wordindex::{Document, Limits, Piece, Word, build};
#[test]
fn suggestions_omit_the_whole_term_and_bound_large_families()
-> Result<(), Box<dyn std::error::Error>> {
    let mut name = vec![Word {
        text: "ind".into(),
        position: 0,
    }];
    for i in 0..64 {
        name.push(Word {
            text: format!("ind{i:02}"),
            position: i + 1,
        });
    }
    let doc = Document {
        identity: vec![1],
        name,
        body: vec![],
    };
    let mut bytes = vec![];
    build(&[doc], &mut bytes, Limits::default())?;
    let p = Piece::open(&bytes, Limits::default())?;
    let terms = p.starting_terms("ind")?;
    assert_eq!(terms.len(), 17);
    assert_eq!(
        (&terms[0], &terms[16]),
        (&"ind00".to_owned(), &"ind16".to_owned())
    );
    assert!(p.starting_terms("ind00")?.is_empty());
    assert!(p.starting_terms("inge")?.is_empty());
    Ok(())
}
