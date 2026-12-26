use jsr_render::{Error, Settings, page, page_count};

const PDF: &[u8] = include_bytes!("data/colors.pdf");

#[test]
fn draws_color_as_pillow_gray_in_page_order() -> Result<(), Error> {
    assert_eq!(page_count(PDF)?, 1);
    let pixels = page(PDF, 1, Settings::default())?;
    assert_eq!((pixels.width, pixels.height), (300, 600));
    assert_eq!(pixels.gray.len(), 180_000);
    assert_eq!(pixels.gray[150 * 300 + 150], 76);
    assert_eq!(pixels.gray[450 * 300 + 150], 29);
    Ok(())
}

#[test]
fn the_display_keeps_the_two_original_colors_and_recognition_keeps_its_bytes() -> Result<(), Error>
{
    let settings = Settings {
        dpi: 72.0,
        max_pixels: 72 * 144,
    };
    let color = jsr_render::color_page(PDF, 1, settings)?;
    let gray = page(PDF, 1, settings)?;
    assert_eq!(
        (color.width, color.height, &color.notes),
        (gray.width, gray.height, &gray.notes)
    );
    let samples = color.rgb.as_chunks::<3>().0;
    assert_eq!(samples[36 * 72 + 36], [255, 0, 0]);
    assert_eq!(samples[108 * 72 + 36], [0, 0, 255]);
    assert_eq!(samples.len(), gray.gray.len());
    for (&[r, g, b], y) in samples.iter().zip(gray.gray) {
        assert_eq!(
            ((u32::from(r) * 19595 + u32::from(g) * 38470 + u32::from(b) * 7471 + 32768) >> 16)
                as u8,
            y
        );
    }
    assert_eq!(
        jsr_render::color_page(
            PDF,
            1,
            Settings {
                max_pixels: 100,
                ..settings
            }
        ),
        Err(Error::OverPixels)
    );
    Ok(())
}

#[test]
fn exact_area_zero_and_resolution() -> Result<(), Error> {
    let settings = Settings {
        dpi: 72.0,
        max_pixels: 72 * 144,
    };
    assert_eq!(page(PDF, 1, settings)?.gray.len(), 72 * 144);
    for max_pixels in [0, 72 * 144 - 1] {
        assert_eq!(
            page(
                PDF,
                1,
                Settings {
                    max_pixels,
                    ..settings
                }
            ),
            Err(Error::OverPixels)
        );
    }
    for dpi in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            page(PDF, 1, Settings { dpi, ..settings }),
            Err(Error::Failed(_))
        ));
    }
    Ok(())
}

#[test]
fn invalid_bytes_and_page_numbers_fail() {
    for bytes in [b"".as_slice(), b"not pdf", b"%PDF-1.7\n1 0 obj <<"] {
        assert!(matches!(page_count(bytes), Err(Error::Failed(_))));
        assert!(matches!(
            page(bytes, 1, Settings::default()),
            Err(Error::Failed(_))
        ));
    }
    for number in [0, 2, usize::MAX] {
        assert!(matches!(
            page(PDF, number, Settings::default()),
            Err(Error::Failed(_))
        ));
    }
}

#[test]
fn cyclic_page_tree_is_a_failure_not_a_zero_page_success() {
    assert!(matches!(
        page_count(include_bytes!("data/cycle.pdf")),
        Err(Error::Failed(_))
    ));
}

#[test]
fn media_box_origin_and_rotation_are_preserved() -> Result<(), Error> {
    let p = page(
        include_bytes!("data/cropped-rotated.pdf"),
        1,
        Settings {
            dpi: 72.0,
            ..Default::default()
        },
    )?;
    assert_eq!((p.width, p.height), (144, 72));
    // CropBox excludes 18 points from the left of the unrotated page, but pdftoppm
    // uses the complete media by default. Pin pixels inside that excluded region too.
    for y in [9, 36, 63] {
        assert_eq!(p.gray[y * 144 + 36], 29);
        assert_eq!(p.gray[y * 144 + 108], 76);
    }
    Ok(())
}

#[test]
fn image_sampling_uses_integer_bounds_and_source_grid() -> Result<(), Error> {
    let settings = Settings {
        dpi: 72.0,
        ..Default::default()
    };
    let p = page(include_bytes!("data/sampling.pdf"), 1, settings)?;
    // Independent Poppler samples for ten alternating black/white source columns.
    let expected = [0u8, 231, 46, 185, 92, 139, 139, 92, 185, 46, 255];
    for (got, expected) in p.gray[4 * 20..4 * 20 + 11].iter().zip(expected) {
        assert!(got.abs_diff(expected) <= 1);
    }
    let p = page(include_bytes!("data/reduced.pdf"), 1, settings)?;
    // Twelve source columns reduce to eleven integer spans, the last averaging two.
    assert_eq!(
        &p.gray[4 * 20..4 * 20 + 11],
        &[0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 127]
    );
    Ok(())
}

#[test]
fn oversized_300_dpi_selects_the_highest_fitting_whole_dpi() -> Result<(), Error> {
    let settings = Settings {
        max_pixels: 100_000,
        ..Default::default()
    };
    let expected_dpi = (150..300)
        .rev()
        .find(|d| {
            let scale = f64::from(*d) / 72.0;
            (72.0 * scale).ceil() * (144.0 * scale).ceil() <= settings.max_pixels as f64
        })
        .unwrap();
    let fixed = page(
        PDF,
        1,
        Settings {
            dpi: f64::from(expected_dpi),
            ..settings
        },
    )?;
    let fitted = page(PDF, 1, settings)?;
    assert_eq!(
        (fitted.width, fitted.height, &fitted.gray),
        (fixed.width, fixed.height, &fixed.gray)
    );
    Ok(())
}

#[test]
fn a_page_only_looked_at_is_drawn_coarser_rather_than_not_at_all() -> Result<(), Error> {
    let settings = Settings {
        max_pixels: 1000,
        ..Default::default()
    };
    assert_eq!(
        page(PDF, 1, settings),
        Err(Error::OverPixels),
        "not to be read"
    );
    let seen = jsr_render::color_page(PDF, 1, settings)?;
    assert_eq!((seen.width, seen.height), (22, 44));
    assert_eq!(seen.rgb[..3], [255, 0, 0]);
    Ok(())
}
