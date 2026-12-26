use jsr_office::odt::saved_cover;
use std::{
    io::{Cursor, Write},
    time::{Duration, Instant},
};
type Test = Result<(), Box<dyn std::error::Error>>;
const MEDIA: &str = "application/vnd.oasis.opendocument.text";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\ntransport-only";
const FIRST: &str =
    r#"<m:file-entry m:full-path="/" m:media-type="application/vnd.oasis.opendocument.text"/>"#;
const CONTENT: &str = r#"<m:file-entry m:full-path="content.xml" m:media-type="text/xml"/>"#;
const COVER: &str =
    r#"<m:file-entry m:full-path="Thumbnails/thumbnail.png" m:media-type="image/png"/>"#;
fn pack(mime: &str, entries: &str, picture: bool) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    let manifest = format!(
        r#"<m:manifest xmlns:m="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">{entries}</m:manifest>"#
    );
    for (name, data) in [
        ("mimetype", mime.as_bytes()),
        ("META-INF/manifest.xml", manifest.as_bytes()),
        ("content.xml", b"ordinary document body".as_slice()),
    ] {
        z.start_file(name, o)?;
        z.write_all(data)?;
    }
    if picture {
        z.start_file("Thumbnails/thumbnail.png", o)?;
        z.write_all(PNG)?;
    }
    Ok(z.finish()?.into_inner())
}
#[test]
fn only_the_declared_saved_png_of_a_simple_plain_letter_can_be_offered() -> Test {
    let until = Instant::now() + Duration::from_secs(8);
    let good = format!("{FIRST}\n{CONTENT}\n{COVER}");
    assert_eq!(
        saved_cover(&pack(MEDIA, &good, true)?, until)?.as_deref(),
        Some(PNG)
    );
    assert_eq!(saved_cover(&pack(MEDIA, &good, false)?, until)?, None);
    for declaration in [
        format!("{FIRST}{CONTENT}"),
        format!("{FIRST}{CONTENT}{COVER}{COVER}"),
        good.replace("image/png", "image/jpeg"),
        format!("{good}<m:other/>"),
        format!(r#"{good}<m:file-entry m:full-path="extra.xml"><m:detail/></m:file-entry>"#),
    ] {
        assert_eq!(saved_cover(&pack(MEDIA, &declaration, true)?, until)?, None);
    }
    assert_eq!(
        saved_cover(
            &pack(
                "application/vnd.oasis.opendocument.spreadsheet",
                &good,
                true
            )?,
            until
        )?,
        None
    );
    assert_eq!(saved_cover(b"A flat letter.", until)?, None);
    Ok(())
}
