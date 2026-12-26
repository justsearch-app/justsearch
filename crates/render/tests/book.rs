//! A whole PDF, page by page: the words of a page stand where the picture shows them, and what
//! cannot be seen says so. Small made pages; the places were measured in the pictures.
use jsr_render::{Before, Book, Error, Word};
mod support;
type Test<T> = Result<T, Box<dyn std::error::Error>>;

/// One page per entry: what it draws and its /Rotate.
fn pdf(pages: &[(&str, u16)]) -> Test<Vec<u8>> {
    let kids: Vec<_> = (0..pages.len())
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    for (i, (draw, rotate)) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Rotate {rotate} \
             /Resources << /Font << /F 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{draw}\nendstream",
            draw.len()
        ));
    }
    Ok(support::file(&objects))
}

fn draw(page: &str) -> Test<(jsr_render::ColorPixels, Vec<Word>)> {
    let book = Book::open(&pdf(&[(page, 0)])?).map_err(|e| format!("{e:?}"))?;
    Ok(book.draw(1, 600, 400_000).map_err(|e| format!("{e:?}"))?)
}

/// The box around everything drawn in the picture: where the ink really is.
fn ink(page: &jsr_render::ColorPixels) -> [f32; 4] {
    let mut at = [f32::MAX, f32::MAX, 0.0, 0.0];
    for (i, px) in page.rgb.as_chunks::<3>().0.iter().enumerate() {
        if px.iter().any(|v| *v < 128) {
            let (x, y) = (
                (i % page.width as usize) as f32,
                (i / page.width as usize) as f32,
            );
            at = [
                at[0].min(x),
                at[1].min(y),
                at[2].max(x + 1.0),
                at[3].max(y + 1.0),
            ];
        }
    }
    at
}

fn around(word: &Word, ink: [f32; 4]) -> bool {
    let [l, t, r, b] = word.rect;
    // Its box holds the ink, and is not much larger than the letters.
    l <= ink[0] + 1.0
        && t <= ink[1] + 1.0
        && r >= ink[2] - 1.0
        && b >= ink[3] - 1.0
        && r - l < (ink[2] - ink[0]) * 1.3 + 8.0
        && b - t < (ink[3] - ink[1]) * 1.8 + 8.0
}

#[test]
fn a_word_stands_where_the_picture_shows_it_also_painted_in_pieces_and_on_a_turned_page() -> Test<()>
{
    let (picture, words) = draw("BT /F 20 Tf 40 100 Td (Kob) Tj [(alt) 30 (becher)] TJ ET")?;
    assert_eq!((picture.width, picture.height), (600, 400));
    let [word] = words.as_slice() else {
        return Err(format!("one word, not {words:?}").into());
    };
    assert_eq!(word.text, "Kobaltbecher");
    assert!(word.seen && around(word, ink(&picture)), "{word:?}");
    assert_eq!(word.edges.len(), 13, "an edge for each letter and the end");
    assert!(word.edges.windows(2).all(|w| w[0] < w[1]));

    let book = Book::open(&pdf(&[("BT /F 20 Tf 40 100 Td (Becher) Tj ET", 90)])?)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(book.size(1).map_err(|e| format!("{e:?}"))?, (200.0, 300.0));
    let (picture, words) = book.draw(1, 400, 400_000).map_err(|e| format!("{e:?}"))?;
    assert_eq!(words.len(), 1);
    assert!(around(&words[0], ink(&picture)), "{:?}", words[0]);
    assert!(words[0].edges.is_empty(), "it runs downwards");
    Ok(())
}

#[test]
fn words_are_parted_by_gaps_and_lines_and_a_letter_painted_twice_counts_once() -> Test<()> {
    let (_, words) = draw(
        "BT /F 20 Tf 40 140 Td (rote Tasse) Tj 0 -30 Td (Kanne) Tj ET \
         BT /F 20 Tf 40.3 110 Td (Kanne) Tj ET BT /F 20 Tf 180 110 Td (Topf) Tj ET",
    )?;
    let said: Vec<_> = words.iter().map(|w| (w.before, w.text.as_str())).collect();
    assert_eq!(
        said[..3],
        [
            (Before::Line, "rote"),
            (Before::Space, "Tasse"),
            (Before::Line, "Kanne")
        ]
    );
    assert_eq!(said.last(), Some(&(Before::Space, "Topf")));

    let (_, bold) =
        draw("BT /F 20 Tf 40 110 Td (K) Tj 40.4 110 Td ET BT /F 20 Tf 40.4 110 Td (K) Tj ET")?;
    assert_eq!(bold.len(), 1);
    assert_eq!(bold[0].text, "K", "painted twice for bold");
    Ok(())
}

#[test]
fn light_words_on_dark_are_seen_and_words_nobody_can_see_say_so() -> Test<()> {
    let dark = "0.05 0.05 0.1 rg 0 0 300 200 re f 0.9 0.9 0.9 rg";
    let text = "BT /F 20 Tf 40 100 Td (Becher) Tj ET";
    let seen =
        |page: &str| -> Test<Vec<bool>> { Ok(draw(page)?.1.iter().map(|w| w.seen).collect()) };
    assert_eq!(seen(&format!("{dark} {text}"))?, [true]);
    assert!(draw(&format!("{dark} {text}"))?.1[0].dark && !draw(text)?.1[0].dark);
    assert_eq!(seen(&format!("1 g {text}"))?, [false], "white on white");
    assert_eq!(
        seen(&format!("{text} 0.5 g 20 80 200 50 re f"))?,
        [false],
        "under a grey box"
    );
    // Off every edge, the last also below the last row.
    for place in ["900 100", "-400 100", "40 900", "900 -5"] {
        assert_eq!(
            seen(&format!("BT /F 20 Tf {place} Td (Becher) Tj ET"))?,
            [false],
            "{place}"
        );
    }
    Ok(())
}

#[test]
fn pages_are_numbered_from_one_and_one_bad_request_spoils_no_other() -> Test<()> {
    let line = |word: &str| format!("BT /F 20 Tf 40 100 Td ({word}) Tj ET");
    let (one, two) = (line("eins"), line("zwei"));
    let book = Book::open(&pdf(&[(&one, 0), (&two, 0)])?).map_err(|e| format!("{e:?}"))?;
    assert_eq!(book.pages(), 2);
    for none in [0, 3, usize::MAX] {
        assert!(matches!(
            book.draw(none, 300, 400_000),
            Err(Error::Failed(_))
        ));
        assert!(matches!(book.words(none), Err(Error::Failed(_))));
    }
    assert!(matches!(book.draw(1, 900, 400_000), Err(Error::OverPixels)));
    let words = book.words(2).map_err(|e| format!("{e:?}"))?;
    assert_eq!(words[0].text, "zwei");
    Ok(())
}
