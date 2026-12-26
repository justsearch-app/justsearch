use jsr_pictures::{DisplayPage, Error, Settings, color_page, display_page, page, shown, sizes};

/// The file, its upright width and height, the colours and how far a lossy decoder may differ.
type Original = (&'static [u8], u32, u32, &'static [u8], u8);

#[test]
fn the_opaque_webp_color_view_preserves_rotation_and_the_reader_admission_limits()
-> Result<(), Error> {
    let area = Settings::default();
    let still = include_bytes!("data/postcard.webp");
    let turned = include_bytes!("data/turned-postcard.webp");
    let lossy = include_bytes!("data/lossy-postcard.webp");
    let originals: &[Original] = &[
        (
            still,
            2,
            3,
            &[
                255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 80, 130, 210,
            ],
            0,
        ),
        (
            turned,
            3,
            2,
            &[
                0, 0, 0, 0, 0, 255, 255, 0, 0, 80, 130, 210, 255, 255, 255, 0, 255, 0,
            ],
            0,
        ),
        // The independent libwebp decoder via Pillow, not a reconstruction from gray.
        (
            lossy,
            2,
            3,
            &[
                73, 73, 73, 155, 155, 155, 23, 29, 36, 247, 252, 255, 0, 6, 30, 114, 130, 154,
            ],
            2,
        ),
    ];
    for &(source, w, h, expected, epsilon) in originals {
        let p = color_page(source, 1, area)?.expect("opaque photograph deserves a color view");
        assert_eq!((p.width, p.height, p.rgb.len()), (w, h, expected.len()));
        assert!(
            p.rgb
                .iter()
                .zip(expected)
                .all(|(&a, &b)| a.abs_diff(b) <= epsilon),
            "{:?}",
            p.rgb
        );
        assert_eq!(
            color_page(source, 1, Settings { max_pixels: 5 }),
            Err(Error::OverPixels)
        );
        assert!(color_page(source, 2, area).is_err());
    }
    for (source, reason) in [
        (
            include_bytes!("data/changing-postcard.webp").as_slice(),
            "animated WebP is not read",
        ),
        (
            include_bytes!("data/decoration.webp").as_slice(),
            "WebP with an alpha channel is not read",
        ),
    ] {
        assert_eq!(
            color_page(source, 1, area),
            Err(Error::Failed(reason.into()))
        );
    }
    Ok(())
}

/// What no words are read from can still be looked at.
#[test]
fn a_moving_webp_shows_its_first_frame_and_a_clear_one_stands_on_white() -> Result<(), Error> {
    let area = Settings::default();
    let moving = include_bytes!("data/changing-postcard.webp");
    let clear = include_bytes!("data/decoration.webp");
    let navy = [40, 51, 89].repeat(9);
    let mut blue = vec![255; 27];
    // Half covered (128 of 255) by 43, 61, 97.
    blue[12..15].copy_from_slice(&[149, 158, 176]);
    for (source, expected) in [(moving.as_slice(), navy), (clear.as_slice(), blue)] {
        assert_eq!(sizes(source)?, [(3, 3)]);
        let DisplayPage::Color(p) = display_page(source, 1, area)? else {
            panic!("a colour picture")
        };
        assert_eq!((p.width, p.height, p.rgb), (3, 3, expected));
        assert!(page(source, 1, area).is_err(), "no words are read from it");
        assert!(display_page(source, 2, area).is_err());
        let small = Settings { max_pixels: 8 };
        // One with more pixels than asked for is given smaller, as every photo.
        let DisplayPage::Color(p) = display_page(source, 1, small)? else {
            panic!("a colour picture")
        };
        assert_eq!((p.width, p.height, p.rgb.len()), (2, 2, 12));
        // Cut within its first picture it is refused, never half shown.
        for end in (0..source.len() / 2).step_by(5) {
            assert!(display_page(&source[..end], 1, area).is_err(), "{end}");
        }
    }
    let own = shown(clear, area)?.rgba;
    assert_eq!((own[3], &own[16..20]), (0, [43, 61, 97, 128].as_slice()));
    Ok(())
}
