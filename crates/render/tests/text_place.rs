//! `q` and `Q` inside a text object: `Q` takes back font, colour and spacing, but the place
//! where the text goes on is no part of what `q` keeps. Files converted to dark colours wrap
//! every piece of text that way. Small made pages only: each is compared with the same page
//! written without the operators in question, pixel by pixel.
use jsr_render::{Book, Settings, color_page};
mod support;
type Test<T> = Result<T, Box<dyn std::error::Error>>;

const SETTINGS: Settings = Settings {
    dpi: 144.,
    max_pixels: 400_000,
};
const WORD: &str = "Kobaltbecher";
/// Two pieces of text as a dark-colour converter writes them, and the same without `q` and `Q`.
const WRAPPED: &str = "BT /F1 12 Tf 20 160 Td q 0.2 0.2 0.2 rg [ (Aufgabe) ] TJ Q \
     /F2 12 Tf q 0.2 0.2 0.2 rg [ -626 (Kobaltbecher) ] TJ Q \
     /F1 12 Tf q 0.2 0.2 0.2 rg [ -626 (zeigen) ] TJ Q ET\n";
const PLAIN: &str = "0.2 0.2 0.2 rg BT /F1 12 Tf 20 160 Td [ (Aufgabe) ] TJ \
     /F2 12 Tf [ -626 (Kobaltbecher) ] TJ /F1 12 Tf [ -626 (zeigen) ] TJ ET\n";

/// One page drawing `page`, with two fonts and the form /Fm drawing `form`.
fn pdf(page: &str, form: &str) -> Test<Vec<u8>> {
    let fonts = "/Font << /F1 4 0 R /F2 5 0 R >>";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] \
             /Resources << {fonts} /XObject << /Fm 7 0 R >> >> /Contents 6 0 R >>"
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(),
        format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 300 200] /Resources << {fonts} >> \
             /Length {} >>\nstream\n{form}\nendstream",
            form.len()
        ),
    ];
    Ok(support::file(&objects))
}

/// Both pages show something, and the same.
fn same(page: &str, plain: &str, form: &str) -> Test<()> {
    let drawn = color_page(&pdf(page, form)?, 1, SETTINGS)?;
    let expected = color_page(&pdf(plain, form)?, 1, SETTINGS)?;
    assert!(expected.rgb.iter().any(|v| *v < 100), "blank: {plain}");
    let differing = drawn
        .rgb
        .iter()
        .zip(&expected.rgb)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differing, 0, "{page}\nis not drawn as\n{plain}");
    assert_eq!(drawn, expected);
    Ok(())
}

#[test]
fn text_goes_on_where_it_stopped_after_a_restore_inside_a_text_object() -> Test<()> {
    same(WRAPPED, PLAIN, "")?;
    // The same after a stray Q earlier on the page, and inside a form.
    same(&format!("Q {WRAPPED}"), PLAIN, "")?;
    let drawn = color_page(&pdf("/Fm Do", WRAPPED)?, 1, SETTINGS)?;
    let expected = color_page(&pdf("/Fm Do", PLAIN)?, 1, SETTINGS)?;
    assert!(drawn == expected, "text inside a form is misplaced");
    Ok(())
}

#[test]
fn a_place_set_between_save_and_restore_stays_after_it() -> Test<()> {
    // Td, Tm and T* also set the line the next Td counts from; nested too.
    same(
        "BT /F1 12 Tf 14 TL 20 160 Td q 30 -20 Td (Eins) Tj Q (Zwei) Tj 0 -20 Td (Drei) Tj \
         q q 1 0 0 1 90 60 Tm (Vier) Tj Q T* Q (Acht) Tj 0 -14 Td (Neun) Tj ET",
        "BT /F1 12 Tf 14 TL 50 140 Td (Eins) Tj (Zwei) Tj 0 -20 Td (Drei) Tj ET \
         BT /F1 12 Tf 90 60 Td (Vier) Tj ET BT /F1 12 Tf 90 46 Td (Acht) Tj ET \
         BT /F1 12 Tf 90 32 Td (Neun) Tj ET",
        "",
    )
}

#[test]
fn a_word_after_a_restore_is_found_at_its_place() -> Test<()> {
    let place = |page: &str| -> Test<_> {
        let (picture, words) = Book::open(&pdf(page, "")?)?.draw(1, 600, 400_000)?;
        let word = words.into_iter().find(|w| w.text == WORD);
        Ok((picture, word.ok_or("the word is there")?.rect))
    };
    let (drawn, at) = place(WRAPPED)?;
    let (plain, expected) = place(PLAIN)?;
    assert_eq!(at, expected);
    assert_eq!(drawn, plain);
    // Aufgabe is 44.7 points wide and the gap 7.5: the word starts at 72.2 of 300 points.
    assert!((144.0..=145.0).contains(&expected[0]), "{expected:?}");
    Ok(())
}

#[test]
fn font_size_spacing_and_colour_are_still_restored() -> Test<()> {
    same(
        "BT /F1 12 Tf 1 Tc 2 Tw 90 Tz 15 TL 0.2 g 20 160 Td \
         q /F2 20 Tf 4 Tc 9 Tw 150 Tz 40 TL 6 Ts 1 Tr 1 0 0 rg (Laut) Tj Q \
         1 0 0 1 20 100 Tm (leise und klein) Tj T* (weiter) Tj ET",
        "BT /F2 20 Tf 4 Tc 150 Tz 6 Ts 1 Tr 20 160 Td (Laut) Tj ET \
         0.2 g BT /F1 12 Tf 1 Tc 2 Tw 90 Tz 0 Ts 0 Tr 20 100 Td (leise und klein) Tj ET \
         BT 20 85 Td (weiter) Tj ET",
        "",
    )
}

#[test]
fn nested_saves_and_places_set_between_them_stay_as_they_were() -> Test<()> {
    // Td counts from the start of the line, which showing text never moves.
    same(
        "BT /F1 12 Tf 20 160 Td q q /F2 12 Tf (Eins) Tj Q Q 0 -20 Td q (Zwei) Tj Q \
         1 0 0 1 20 100 Tm q q (Drei) Tj Q Q 0 -20 Td (Vier) Tj ET",
        "BT /F2 12 Tf 20 160 Td (Eins) Tj ET BT /F1 12 Tf 20 140 Td (Zwei) Tj ET \
         BT 20 100 Td (Drei) Tj ET BT 20 80 Td (Vier) Tj ET",
        "",
    )
}

#[test]
fn a_restore_without_its_save_stays_as_it_was() -> Test<()> {
    // The first takes the page back to its first state, the text's place included.
    same(
        "BT /F1 12 Tf 20 160 Td (Eins) Tj Q /F1 12 Tf 60 90 Td (Zwei) Tj ET",
        "BT /F1 12 Tf 20 160 Td (Eins) Tj ET BT 60 90 Td (Zwei) Tj ET",
        "",
    )?;
    // Every further one does nothing.
    same(
        "Q BT /F1 12 Tf 20 160 Td (Eins) Tj Q (Zwei) Tj Q Q 0 -20 Td (Drei) Tj ET",
        "BT /F1 12 Tf 20 160 Td (Eins) Tj (Zwei) Tj 0 -20 Td (Drei) Tj ET",
        "",
    )
}

#[test]
fn saves_outside_text_objects_stay_as_they_were() -> Test<()> {
    same(
        "q 0 0 1 rg 1 0 0 1 50 0 cm BT /F1 12 Tf 20 160 Td (Eins) Tj ET Q \
         BT /F1 12 Tf 20 160 Td (Zwei) Tj ET",
        "0 0 1 rg BT /F1 12 Tf 70 160 Td (Eins) Tj ET 0 g BT 20 160 Td (Zwei) Tj ET",
        "",
    )?;
    // Text shown outside any text object, against the rules: Q takes its place back.
    same(
        "BT /F1 12 Tf 20 160 Td ET q BT 60 90 Td (Eins) Tj ET Q (Zwei) Tj",
        "BT /F1 12 Tf 60 90 Td (Eins) Tj ET BT 20 160 Td (Zwei) Tj ET",
        "",
    )
}

#[test]
fn a_form_inside_a_text_object_does_not_move_its_text() -> Test<()> {
    let plain = "/Fm Do BT /F1 12 Tf 20 160 Td (Eins) Tj (Zwei) Tj 0 -20 Td (Drei) Tj ET";
    for form in [
        "BT /F2 12 Tf 60 60 Td (Innen) Tj ET",
        "BT /F2 12 Tf 60 60 Td q (Innen) Tj Q ET",
        // Its text object left open, and a restore too many.
        "BT /F2 12 Tf 60 60 Td q (Innen) Tj",
        "BT /F2 12 Tf 60 60 Td (Innen) Tj Q ET",
    ] {
        for draw in ["/Fm Do", "q /Fm Do Q"] {
            let page =
                format!("BT /F1 12 Tf 20 160 Td (Eins) Tj {draw} (Zwei) Tj 0 -20 Td (Drei) Tj ET");
            same(&page, plain, form)?;
        }
    }
    Ok(())
}
