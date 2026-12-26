/// Physical sheets explicitly listed in this direct picture's own saved reading.
/// Do not invent a missing sheet or interpret a text offset as a physical image.
pub(super) fn saved_picture_pages(record: &jsr_record::Record<'_>) -> Option<u32> {
    fn contiguous<'a>(pages: impl Iterator<Item = &'a str>) -> Option<u32> {
        let mut last = 0u32;
        for page in pages {
            let n = page.parse::<u32>().ok()?;
            if n != last.checked_add(1)? {
                return None;
            }
            last = n;
        }
        (last > 1).then_some(last)
    }
    let picture = jsr_extract::Kind::Picture.maker();
    if record.kind == "text" && record.form == 1 && record.maker == picture.as_bytes() {
        let saved = record.parts.iter().find(|p| p.name == "to-recognize")?;
        return contiguous(std::str::from_utf8(saved.bytes).ok()?.lines());
    }
    let composed = record.composition().ok()??;
    if composed.maker.reader != picture {
        return None;
    }
    contiguous(composed.sources.pages.iter().map(|(page, _)| page.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsr_record::{Part, Record};

    #[test]
    fn only_a_direct_pictures_saved_sequence_supports_sheet_choices() {
        let picture = jsr_extract::Kind::Picture.maker();
        let other = jsr_extract::Kind::Pdf.maker();
        for (maker, sheets, want) in [
            (picture.as_bytes(), &b"1\n2\n3\n"[..], Some(3)),
            (picture.as_bytes(), &b"1\n"[..], None),
            (other.as_bytes(), &b"1\n2\n3\n"[..], None),
            (picture.as_bytes(), &b"1\n3\n"[..], None),
        ] {
            let r = Record {
                bytes: &[],
                key: &[],
                fingerprint: &[],
                kind: "text",
                form: 1,
                given: &[],
                maker,
                bounds: &[],
                parts: vec![Part {
                    name: "to-recognize",
                    bytes: sheets,
                }],
            };
            assert_eq!(saved_picture_pages(&r), want);
        }
    }
}
