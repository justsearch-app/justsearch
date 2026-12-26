#![allow(clippy::panic)]
use jsr_recognize::{Array, Dictionary, GrayPage, Network, read_page};
struct Refuse;
impl Network for Refuse {
    fn run(&mut self, _: Array) -> Result<Array, String> {
        Err("unexpected network call".into())
    }
}
#[test]
fn empty_page_never_runs_a_network() {
    let d = Dictionary::from_inference_yml("PostProcess:\n  character_dict:\n  - a\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut a = Refuse;
    let mut b = Refuse;
    let mut c = Refuse;
    let page = GrayPage::new(0, 0, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        read_page(page, &mut a, &mut b, &mut c, &d, &mut []),
        Ok(vec![])
    );
}
#[test]
fn trust_boundaries_refuse_inconsistent_and_nonfinite_arrays() {
    assert!(Array::new(vec![usize::MAX, 2], vec![]).is_err());
    assert!(Array::new(vec![1], vec![f32::NAN]).is_err());
    assert!(Array::new(vec![1], vec![f32::INFINITY]).is_err());
    assert!(Array::new(vec![2, 3], vec![0.; 5]).is_err());
    assert!(GrayPage::new(50_000_001, 1, &[]).is_err());
    assert!(GrayPage::new(usize::MAX, 2, &[]).is_err());
    assert!(GrayPage::new(2, 3, &[0; 5]).is_err());
}
#[test]
fn ctc_blanks_separate_repeats_and_dictionary_is_the_models() {
    let d=Dictionary::from_inference_yml("Global:\n  name: other\nPostProcess:\n  character_dict:\n  - a\n  - ''''\n  - \"\\u00df\"\n  - 字\n").unwrap_or_else(|e|panic!("{e}"));
    assert_eq!(d.len(), 6); // blank, a, apostrophe, ß, 字, added space
    let mut values = vec![];
    for idx in [1, 1, 0, 1, 2, 3, 4, 5] {
        let mut row = vec![0.; 6];
        row[idx] = 1.;
        values.extend(row);
    }
    assert_eq!(d.decode(&values), Ok(("aa'ß字 ".into(), 1.)));
    assert!(d.decode(&[1.]).is_err());
    assert!(Dictionary::from_inference_yml("character_dict: [a]").is_err());
    assert!(
        Dictionary::from_inference_yml("PostProcess:\n  character_dict:\n  - *unknown\n").is_err()
    );
}
struct WrongShape;
impl Network for WrongShape {
    fn run(&mut self, _: Array) -> Result<Array, String> {
        Array::new(vec![1], vec![0.])
    }
}
#[test]
fn wrong_model_output_is_an_error_before_the_next_network() {
    let d = Dictionary::from_inference_yml("PostProcess:\n  character_dict:\n  - a\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut detector = WrongShape;
    let mut orientation = Refuse;
    let mut reader = Refuse;
    let pixels = vec![255; 64 * 64];
    let page = GrayPage::new(64, 64, &pixels).unwrap_or_else(|e| panic!("{e}"));
    let error = read_page(
        page,
        &mut detector,
        &mut orientation,
        &mut reader,
        &d,
        &mut [],
    )
    .err()
    .unwrap_or_default();
    assert!(error.contains("detector output shape"));
}
