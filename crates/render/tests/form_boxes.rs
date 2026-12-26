//! Forms to fill in: tick boxes that by the PDF rules show nothing are no reason to refuse a
//! page; anything else that could not be drawn still is. Small made files only.
use jsr_render::{Error, Settings, color_page, page};
mod support;
type Test<T> = Result<T, Box<dyn std::error::Error>>;

const TEXT: &str = "BT /F 14 Tf 1 0 0 1 20 160 Tm (Steuererklaerung 2022) Tj ET\n";
/// The ticked picture of a box: a black square.
const TICK: &str = "6 0 R";
const SETTINGS: Settings = Settings {
    dpi: 72.,
    max_pixels: 200_000,
};

/// A tick box at 40,100 to 52,112. `state` is its current state, `states` its pictures.
fn tick(flags: u32, state: Option<&str>, states: &str) -> String {
    let state = state.map(|s| format!("/AS /{s}")).unwrap_or_default();
    format!(
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Rect [40 100 52 112] /F {flags} {state} \
         /AP << /N << {states} >> >> >>"
    )
}

/// One page with the text line, `draw` after it, the given annotations and a picture that
/// cannot be decoded, named /Bad.
fn pdf(annotations: &[String], draw: &str) -> Test<Vec<u8>> {
    let content = format!("{TEXT}{draw}");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F 4 0 R >> \
             /XObject << /Bad 7 0 R >> >> /Contents 5 0 R /Annots [{}] >>",
            annotations.join(" ")
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /XObject /Subtype /Form /BBox [0 0 12 12] /Length 14 >>\nstream\n0 0 12 12 re f\nendstream".into(),
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Filter /DCTDecode /Length 4 >>\nstream\nJUNK\nendstream"
            .into(),
    ];
    Ok(support::file(&objects))
}

fn refused(bytes: &[u8]) -> bool {
    matches!(color_page(bytes, 1, SETTINGS), Err(Error::Failed(r)) if r.contains("could not be drawn completely"))
}

#[test]
fn unticked_boxes_without_an_off_picture_leave_the_page_drawn_with_its_text() -> Test<()> {
    // As tax forms keep them: state Off, or no state, and only the ticked picture.
    let file = pdf(
        &[
            tick(4, Some("Off"), &format!("/1 {TICK}")),
            tick(4, None, &format!("/Yes {TICK}")),
        ],
        "",
    )?;
    let drawn = color_page(&file, 1, SETTINGS)?;
    // No tick: the box stays white. The text is drawn.
    let at = |x: u32, y: u32| drawn.rgb[((y * drawn.width + x) * 3) as usize];
    assert!((41..51).all(|x| (89..99).all(|y| at(x, y) == 255)));
    assert!((20..180).any(|x| (25..45).any(|y| at(x, y) < 100)));
    // Reading by recognition takes the same page.
    let gray = page(&file, 1, SETTINGS)?;
    assert_eq!(gray.width, drawn.width);
    Ok(())
}

#[test]
fn a_hidden_box_beside_an_appearance_that_cannot_be_drawn_is_still_refused() -> Test<()> {
    // The library skips the hidden box without a warning; the broken one warns once.
    let broken = "<< /Type /Annot /Subtype /Widget /Rect [60 100 72 112] /F 4 /AP << /N 5 >> >>";
    let file = pdf(
        &[tick(2, Some("Off"), &format!("/1 {TICK}")), broken.into()],
        "",
    )?;
    assert!(refused(&file));
    Ok(())
}

#[test]
fn a_ticked_box_without_its_picture_is_refused() -> Test<()> {
    let file = pdf(&[tick(4, Some("1"), &format!("/2 {TICK}"))], "")?;
    assert!(refused(&file));
    Ok(())
}

#[test]
fn another_warning_beside_an_unticked_box_is_refused() -> Test<()> {
    let file = pdf(
        &[tick(4, Some("Off"), &format!("/1 {TICK}"))],
        "q 20 0 0 20 100 20 cm /Bad Do Q",
    )?;
    assert!(refused(&file));
    Ok(())
}
