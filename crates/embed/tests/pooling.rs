use jsr_embed::{DIMENSIONS, Error, MAX_TOKENS, pool};

#[test]
fn pools_only_selected_rows_and_returns_unit_length() -> Result<(), Error> {
    let mut hidden = [0.0; 3 * DIMENSIONS];
    hidden[0] = 6.0;
    hidden[DIMENSIONS + 2] = 100.0;
    hidden[2 * DIMENSIONS + 1] = 8.0;

    let mut expected = [0.0; DIMENSIONS];
    expected[0] = 0.6;
    expected[1] = 0.8;
    assert_eq!(pool(&hidden, &[1, 0, 1])?, expected);
    Ok(())
}

#[test]
fn refuses_invalid_shapes_masks_and_vectors() {
    let row = [0.0; DIMENSIONS];
    assert!(matches!(pool(&row, &[1, 1]), Err(Error::Tensor(_))));
    assert!(matches!(
        pool(&[], &[1; MAX_TOKENS + 1]),
        Err(Error::Tensor(_))
    ));
    assert!(matches!(
        pool(&[1.0; DIMENSIONS], &[2]),
        Err(Error::Tensor(_))
    ));
    assert!(matches!(pool(&row, &[0]), Err(Error::Tensor(_))));
    assert!(matches!(pool(&row, &[1]), Err(Error::Tensor(_))));
    assert!(matches!(
        pool(&[f32::NAN; DIMENSIONS], &[1]),
        Err(Error::Tensor(_))
    ));
}
