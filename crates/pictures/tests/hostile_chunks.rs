use jsr_pictures::{Error, Settings, page, page_count};

fn jpeg_tiff(width: u32, height: u32, jpeg: &[u8]) -> Vec<u8> {
    let entries: [(u16, u16, u32, u32); 10] = [
        (256, 4, 1, width),
        (257, 4, 1, height),
        (258, 3, 1, 8),
        (259, 3, 1, 7),
        (262, 3, 1, 2),
        (273, 4, 1, 8 + 2 + 10 * 12 + 4),
        (277, 3, 1, 3),
        (278, 4, 1, height),
        (279, 4, 1, jpeg.len() as u32),
        (284, 3, 1, 1),
    ];
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(jpeg);
    out
}

#[test]
fn jpeg_strip_dimensions_are_checked_before_decoding() {
    // The TIFF declares one pixel, but the actual JPEG is 2x3. It must not
    // allocate/decode the larger JPEG then silently discard the extra pixels.
    let bytes = jpeg_tiff(1, 1, include_bytes!("data/turned.jpeg"));
    assert!(matches!(
        page(&bytes, 1, Settings::default()),
        Err(Error::Failed(_))
    ));
}

#[test]
fn matching_jpeg_strip_still_decodes() -> Result<(), Error> {
    let bytes = jpeg_tiff(2, 3, include_bytes!("data/turned.jpeg"));
    let pixels = page(&bytes, 1, Settings::default())?;
    assert_eq!((pixels.width, pixels.height, pixels.gray.len()), (2, 3, 6));
    Ok(())
}

#[test]
fn tile_size_is_checked_independently_of_page_size() {
    let entries: [(u16, u32); 10] = [
        (256, 1),
        (257, 1),
        (258, 8),
        (259, 1),
        (262, 1),
        (277, 1),
        (322, u32::MAX),
        (323, u32::MAX),
        (324, 8 + 2 + 10 * 12 + 4),
        (325, 1),
    ];
    let mut bytes = b"II*\0\x08\0\0\0".to_vec();
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, value) in entries {
        bytes.extend_from_slice(&tag.to_le_bytes());
        bytes.extend_from_slice(&4u16.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.push(0);
    assert!(matches!(
        page(&bytes, 1, Settings::default()),
        Err(Error::Failed(_))
    ));
}

#[test]
fn planar_strip_count_is_checked_while_reading_the_directory() {
    let mut bytes = jpeg_tiff(1, u32::MAX, include_bytes!("data/turned.jpeg"));
    for i in 0..10 {
        let offset = 10 + i * 12;
        let tag = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        let value = match tag {
            278 => 1u32,
            284 => 2u32,
            _ => continue,
        };
        bytes[offset + 8..offset + 12].copy_from_slice(&value.to_le_bytes());
    }
    assert!(matches!(page_count(&bytes), Err(Error::Failed(_))));
    assert!(matches!(
        page(&bytes, 1, Settings::default()),
        Err(Error::Failed(_))
    ));
}

#[test]
fn planar_tile_count_is_checked_while_reading_the_directory() {
    let mut bytes = jpeg_tiff(u32::MAX, u32::MAX, include_bytes!("data/turned.jpeg"));
    for i in 0..10 {
        let offset = 10 + i * 12;
        let tag = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        let (tag, value) = match tag {
            258 => (258u16, 1u32),
            259 => (259, 1),
            273 => (324, 134),
            278 => (322, 1),
            279 => (323, 1),
            284 => (284, 2),
            _ => continue,
        };
        bytes[offset..offset + 2].copy_from_slice(&tag.to_le_bytes());
        bytes[offset + 8..offset + 12].copy_from_slice(&value.to_le_bytes());
    }
    // Add TileByteCounts by replacing the no-longer-needed compression tag.
    bytes[10 + 3 * 12..10 + 3 * 12 + 2].copy_from_slice(&325u16.to_le_bytes());
    assert!(matches!(page_count(&bytes), Err(Error::Failed(_))));
}
