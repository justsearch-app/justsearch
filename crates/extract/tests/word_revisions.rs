//! Invented Word paragraphs: one deleted and one retained labelled drawing.
//! Both packages contain only the document, its two small vector labels,
//! content types and the internal part relationships.
use jsr_extract::{Limits, extract};
use std::path::Path;

#[test]
fn deleted_drawings_are_not_searchable_and_live_drawings_still_are() -> Result<(), String> {
    for name in ["tracked-picture-vml.docx", "tracked-picture-drawingml.docx"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(name);
        let got = extract(&path, &Limits::default()).map_err(|e| e.reason)?;
        assert_eq!(
            got.text, "Bodyfirstword\n\nLivepictureword\n\nBodylastword",
            "{name}"
        );
    }
    Ok(())
}
