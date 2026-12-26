use jsr_render::{Error, Settings, page};
mod support;

// Construct real PDFs so failures exercise the public renderer, including inline images.
fn pdf(content: &[u8], image: &[u8]) -> Vec<u8> {
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1 1] /Resources << /XObject << /Im 5 0 R >> >> /Contents 4 0 R >>".to_vec(),
        stream("", content),
        image.to_vec(),
    ];
    support::file(&objects)
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

fn refused(bytes: &[u8]) {
    assert!(matches!(
        page(bytes, 1, Settings::default()),
        Err(Error::OverPixels | Error::Failed(_))
    ));
}

#[test]
fn enormous_image_dictionary_is_checked_before_each_filter() {
    for filter in [
        "/CCITTFaxDecode",
        "/JBIG2Decode",
        "/JPXDecode",
        "/DCTDecode",
        "/FlateDecode",
    ] {
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width 4294967295 /Height 4294967295 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter {filter} /DecodeParms << /Columns 4294967295 /K -1 >>"
        );
        refused(&pdf(b"/Im Do", &stream(&dict, &[0])));
    }
    refused(&pdf(
        b"/Im Do",
        &stream(
            "/Type /XObject /Subtype /Image /Width 4294967295 /Height 4294967295 /ColorSpace /DeviceGray /BitsPerComponent 8",
            &[0],
        ),
    ));
}

#[test]
fn enormous_inline_image_is_checked_before_decoding() {
    refused(&pdf(
        b"BI /W 4294967295 /H 4294967295 /CS /G /BPC 8 ID x EI",
        b"null",
    ));
}

#[test]
fn predictor_row_size_is_checked_before_scratch_allocation() {
    // zlib-compressed single zero byte. The image is tiny, but its predictor isn't.
    let compressed = [120, 156, 99, 0, 0, 0, 1, 0, 1];
    for params in [
        "/Predictor 2 /Columns 9223372036854775807 /Colors 1 /BitsPerComponent 1",
        "/Predictor 2 /Columns 0 /Colors 1 /BitsPerComponent 8",
        "/Predictor 12 /Columns 1 /Colors 0 /BitsPerComponent 8",
        "/Predictor 12 /Columns 1 /Colors 255 /BitsPerComponent 16",
    ] {
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /DecodeParms << {params} >>"
        );
        refused(&pdf(b"/Im Do", &stream(&dict, &compressed)));
    }
}

#[test]
fn ccitt_columns_are_checked_independently_of_image_width() {
    let dict = "/Type /XObject /Subtype /Image /Width 1 /Height 4294967295 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /CCITTFaxDecode /DecodeParms << /Columns 4294967295 /K -1 >>";
    refused(&pdf(b"/Im Do", &stream(dict, &[0])));
}

#[test]
fn jpeg2000_codestream_dimensions_are_checked_before_decoding() {
    // A valid one-pixel grayscale codestream produced by OpenJPEG. Change only
    // its SIZ image and tile dimensions, independently of the PDF dictionary.
    let mut data = include_bytes!("data/one-pixel.j2c").to_vec();
    for offset in [8, 12, 24, 28] {
        data[offset..offset + 4].copy_from_slice(&0x7fff_ffffu32.to_be_bytes());
    }
    let dict = "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /JPXDecode";
    refused(&pdf(b"/Im Do", &stream(dict, &data)));
}

#[test]
fn valid_jpeg2000_codestream_still_decodes() -> Result<(), Error> {
    let dict = "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /JPXDecode";
    let p = page(
        &pdf(
            b"/Im Do",
            &stream(dict, include_bytes!("data/one-pixel.j2c")),
        ),
        1,
        Settings::default(),
    )?;
    assert!(p.gray.iter().all(|&v| v == 255));
    Ok(())
}
