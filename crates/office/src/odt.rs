//! Bounded OpenDocument reader. External resources are never opened.
use crate::{Document, Error, Limits};
use std::io::{Read, Seek};
pub const VERSION: &str = "2";
pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Document, Error> {
    read_with(input, limits, None)
}
pub fn read_with<R: Read + Seek>(
    input: R,
    limits: &Limits,
    access: Option<crate::embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    crate::odf::read(input, limits, "odt", access)
}
pub fn read_path(path: &std::path::Path, limits: &Limits) -> Result<Document, Error> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > limits.max_input_bytes {
        return Err(Error::TooLarge("input file size"));
    }
    read(std::io::BufReader::new(file), limits)
}

/// Returns the editor-saved, first-page PNG of an explicitly supported *ordinary*
/// ODT, not a document rendering. Never follows outside links or searches for
/// another image. The caller must enforce ordinary file identity and decode
/// the PNG within the same confined, bounded drawing helper.
pub fn saved_cover(bytes: &[u8], deadline: std::time::Instant) -> Result<Option<Vec<u8>>, Error> {
    const MIME: &str = "application/vnd.oasis.opendocument.text";
    const MANIFEST: &str = "META-INF/manifest.xml";
    const COVER: &str = "Thumbnails/thumbnail.png";
    let limits = Limits {
        max_input_bytes: 30 << 20,
        max_entries: 1024,
        max_part_bytes: 1 << 20,
        max_total_bytes: (1 << 20) + (64 << 10) + 128,
        max_depth: 8,
        deadline: Some(deadline),
        ..Default::default()
    };
    if bytes.len() as u64 > limits.max_input_bytes || !bytes.starts_with(b"PK") {
        return Ok(None);
    }
    let mut pkg = crate::package::Package::open(std::io::Cursor::new(bytes), &limits)?.exact();
    if pkg.claimed_size("mimetype") > 128
        || pkg.claimed_size(MANIFEST) > 64 << 10
        || !pkg.has("content.xml")
        || !pkg.has(COVER)
        || pkg.claimed_size(COVER) > 1 << 20
        || pkg.part("mimetype")?.as_deref() != Some(MIME)
    {
        return Ok(None);
    }
    let Some(manifest) = pkg.part(MANIFEST)? else {
        return Ok(None);
    };
    if manifest.len() > 64 << 10 || !crate::odf::simple_cover_manifest(&manifest, &limits)? {
        return Ok(None);
    }
    let png = pkg.part_bytes(COVER)?;
    Ok(png.filter(|p| p.starts_with(b"\x89PNG\r\n\x1a\n")))
}
