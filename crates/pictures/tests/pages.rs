use jsr_pictures::{Error, Settings, page, page_count};

const PNG: &[u8] = include_bytes!("data/color.png");
const TIFF: &[u8] = include_bytes!("data/color.tiff");
const JPEG: &[u8] = include_bytes!("data/turned.jpeg");
const PAGES: &[u8] = include_bytes!("data/pages.tiff");

#[test]
fn signatures_and_pillow_gray() -> Result<(), Error> {
    for bytes in [PNG, TIFF] {
        assert_eq!(page_count(bytes)?, 1);
        let p = page(bytes, 1, Settings::default())?;
        assert_eq!((p.width, p.height), (2, 3));
        assert_eq!(p.gray, [76, 150, 29, 255, 0, 124]);
    }
    Ok(())
}

#[test]
fn jpeg_exif_turns_dimensions_and_pixels() -> Result<(), Error> {
    assert_eq!(page_count(JPEG)?, 1);
    let p = page(JPEG, 1, Settings::default())?;
    assert_eq!((p.width, p.height), (3, 2));
    for (got, expected) in p.gray.iter().zip([0u8, 29, 76, 124, 255, 150]) {
        assert!(got.abs_diff(expected) <= 1);
    }
    Ok(())
}

#[test]
fn bounds_are_per_page_even_behind_a_larger_page() -> Result<(), Error> {
    assert_eq!(page_count(PAGES)?, 2);
    let settings = Settings { max_pixels: 1 };
    assert_eq!(page(PAGES, 1, settings), Err(Error::OverPixels));
    let p = page(PAGES, 2, settings)?;
    assert_eq!((p.width, p.height, p.gray), (1, 1, vec![123]));
    for bytes in [PNG, TIFF, JPEG] {
        assert_eq!(
            page(bytes, 1, Settings { max_pixels: 5 }),
            Err(Error::OverPixels)
        );
        assert_eq!(
            page(bytes, 1, Settings { max_pixels: 0 }),
            Err(Error::OverPixels)
        );
        assert_eq!(page(bytes, 1, Settings { max_pixels: 6 })?.gray.len(), 6);
    }
    Ok(())
}

#[test]
fn invalid_bytes_and_page_numbers_fail() {
    for bytes in [
        b"".as_slice(),
        b"not image",
        &PNG[..40],
        &TIFF[..20],
        &JPEG[..60],
    ] {
        assert!(matches!(
            page(bytes, 1, Settings::default()),
            Err(Error::Failed(_))
        ));
    }
    for bytes in [PNG, TIFF, JPEG] {
        for number in [0, 2, usize::MAX] {
            assert!(matches!(
                page(bytes, number, Settings::default()),
                Err(Error::Failed(_))
            ));
        }
    }
}

#[test]
fn group3_tiff_decodes_its_strips() -> Result<(), Error> {
    let bytes = include_bytes!("data/group3.tiff");
    assert_eq!(page_count(bytes)?, 1);
    let p = page(bytes, 1, Settings::default())?;
    assert_eq!((p.width, p.height), (6, 4));
    let expected: Vec<u8> = (0..4)
        .flat_map(|y| (0..6).map(move |x| if (x + 2 * y) % 3 == 0 { 0 } else { 255 }))
        .collect();
    assert_eq!(p.gray, expected);
    Ok(())
}

#[test]
fn sixteen_bit_gray_scales_the_full_range() -> Result<(), Error> {
    for bytes in [
        include_bytes!("data/gray16.png").as_slice(),
        include_bytes!("data/gray16.tiff"),
    ] {
        let p = page(bytes, 1, Settings::default())?;
        assert_eq!((p.width, p.height), (5, 1));
        assert_eq!(p.gray, [0, 0, 1, 1, 255]);
    }
    Ok(())
}

#[test]
fn tiff_layouts_match_pillow_l() -> Result<(), Error> {
    for (source, expected) in [
        (
            include_bytes!("data/palette.tiff").as_slice(),
            include_bytes!("data/palette.gray").as_slice(),
        ),
        (
            include_bytes!("data/cmyk.tiff").as_slice(),
            include_bytes!("data/cmyk.gray").as_slice(),
        ),
        (
            include_bytes!("data/alpha.tiff").as_slice(),
            include_bytes!("data/alpha.gray").as_slice(),
        ),
        (
            include_bytes!("data/float.tiff").as_slice(),
            include_bytes!("data/float.gray").as_slice(),
        ),
    ] {
        let p = page(source, 1, Settings::default())?;
        assert_eq!(p.gray.len(), expected.len());
        for (got, expected) in p.gray.iter().zip(expected) {
            assert!(got.abs_diff(*expected) <= 1);
        }
    }
    Ok(())
}
#[test]
fn malformed_exif_is_unturned_with_a_note() -> Result<(), Error> {
    // Drop the existing APP1 directory, retaining exactly the same compressed picture.
    let mut base = JPEG.to_vec();
    let start = base
        .windows(2)
        .position(|w| w == [255, 225])
        .ok_or_else(|| Error::Failed("fixture EXIF".into()))?;
    let len = u16::from_be_bytes([base[start + 2], base[start + 3]]) as usize;
    base.drain(start..start + 2 + len);
    let expected = page(&base, 1, Settings::default())?;
    let mut bad = vec![
        b"XX*\0\x08\0\0\0".to_vec(),
        b"II*\0\xf0\xff\xff\xff".to_vec(),
        b"II*\0\x08\0\0\0\x05\0\x12\x01".to_vec(),
    ];
    for value in [0u16, 9, 65535] {
        let mut tiff = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        tiff.extend(value.to_le_bytes());
        tiff.extend([0; 6]);
        bad.push(tiff);
    }
    for directory in bad {
        let mut jpeg = vec![255, 216, 255, 225];
        jpeg.extend(((directory.len() + 8) as u16).to_be_bytes());
        jpeg.extend(b"Exif\0\0");
        jpeg.extend(directory);
        jpeg.extend(&base[2..]);
        let got = page(&jpeg, 1, Settings::default())?;
        assert_eq!((got.width, got.height), (expected.width, expected.height));
        assert_eq!(got.gray, expected.gray);
        assert!(!got.notes.is_empty());
    }
    Ok(())
}
