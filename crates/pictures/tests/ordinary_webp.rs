use jsr_pictures::{Error, Settings, page, page_count};

const STILL: &[u8] = include_bytes!("data/postcard.webp");
const TURNED: &[u8] = include_bytes!("data/turned-postcard.webp");
const LOSSY: &[u8] = include_bytes!("data/lossy-postcard.webp");

#[test]
fn one_photograph_uses_the_same_visible_gray_and_orientation_as_other_formats() -> Result<(), Error>
{
    for image in [STILL, TURNED, LOSSY] {
        assert_eq!(page_count(image)?, 1);
        assert!(page(image, 2, Settings::default()).is_err());
        assert_eq!(
            page(image, 1, Settings { max_pixels: 5 }),
            Err(Error::OverPixels)
        );
    }
    let plain = page(STILL, 1, Settings::default())?;
    assert_eq!(
        (plain.width, plain.height, plain.gray),
        (2, 3, vec![76, 150, 29, 255, 0, 124])
    );
    let turned = page(TURNED, 1, Settings::default())?;
    assert_eq!(
        (turned.width, turned.height, turned.gray),
        (3, 2, vec![0, 29, 76, 124, 255, 150])
    );
    assert!(turned.notes.is_empty());
    let lossy = page(LOSSY, 1, Settings::default())?;
    assert_eq!((lossy.width, lossy.height, lossy.gray.len()), (2, 3, 6));
    Ok(())
}

#[test]
fn ordinary_animation_and_translucent_design_are_not_one_opaque_page() {
    for (image, reason) in [
        (
            include_bytes!("data/changing-postcard.webp").as_slice(),
            "animated WebP is not read",
        ),
        (
            include_bytes!("data/decoration.webp").as_slice(),
            "WebP with an alpha channel is not read",
        ),
    ] {
        assert_eq!(page_count(image), Err(Error::Failed(reason.into())));
        assert_eq!(
            page(image, 1, Settings::default()),
            Err(Error::Failed(reason.into()))
        );
    }
}
