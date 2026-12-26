use jsr_wordindex::{Document, Limits, Piece, Result, View, Word, build, live_spellings_while};
use std::collections::BTreeSet;
fn piece(words: &[&str]) -> Result<Vec<u8>> {
    let docs = words
        .iter()
        .enumerate()
        .map(|(i, w)| Document {
            identity: vec![i as u8],
            name: Vec::new(),
            body: vec![Word {
                text: (*w).into(),
                position: 0,
            }],
        })
        .collect::<Vec<_>>();
    let mut b = Vec::new();
    build(&docs, &mut b, Limits::default())?;
    Ok(b)
}
#[test]
fn find_complete_marked_spellings_in_an_old_sorted_dictionary_not_in_removed_files() -> Result<()> {
    let a = piece(&[
        "safe",
        "sardine",
        "saric",
        "sarić",
        "ša",
        "šara",
        "šarič",
        "šarić",
        "są",
        "unrelated",
    ])?;
    let b = piece(&["sarić", "šarić", "ćarić"])?;
    let pa = Piece::open(&a, Limits::default())?;
    let pb = Piece::open(&b, Limits::default())?;
    let gone = BTreeSet::from([6]);
    let none = BTreeSet::new();
    let views = [
        View {
            piece: &pa,
            dead: &gone,
        },
        View {
            piece: &pb,
            dead: &none,
        },
    ];
    let cols: [&[char]; 5] = [
        &['s', 'ś', 'š'],
        &['a', 'á', 'ą'],
        &['r', 'ř'],
        &['i', 'í'],
        &['c', 'ć', 'č'],
    ];
    assert_eq!(
        live_spellings_while(&views, &cols, "saric", || true)?,
        Some(vec!["sarić".into(), "šarić".into()])
    );
    assert_eq!(
        live_spellings_while(&views, &cols, "saric", || false)?,
        None
    );
    let too_many = piece(&["aa", "aá", "aâ", "aä", "áa", "áá", "áâ", "áä", "âa", "âá"])?;
    let p = Piece::open(&too_many, Limits::default())?;
    let v = [View {
        piece: &p,
        dead: &none,
    }];
    assert_eq!(
        live_spellings_while(
            &v,
            &[&['a', 'á', 'â', 'ä'], &['a', 'á', 'â', 'ä']],
            "aa",
            || true
        )?,
        None
    );
    Ok(())
}
