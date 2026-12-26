//! The lines text recognition read, with their places on the drawn page. Text
//! positions from the ordinary PDF reader are deliberately not reconstructed.
use crate::reading;
use jsr_record::{PageSource, Recognition, Recognized, Record};
use std::collections::BTreeMap;

/// The recognition of one page's pixels that a composed reading was made from.
fn reading(
    served: &Record<'_>,
    composition: &jsr_record::Composition,
    pixels: &[u8; 32],
    load: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let fp = served.fingerprint.try_into().ok()?;
    let rec = Recognized {
        pixels: *pixels,
        maker: composition.maker.model.clone(),
        outcome: Recognition::NoText,
    };
    // The record's own encoder constructs the exact key. The outcome is a part,
    // not a key field; obtain this one key without enumerating the catalogue.
    let empty = if composition.sources.cheap {
        rec.encode_cheap(fp, "", &[], None)
    } else {
        rec.encode(fp, "", &[])
    }
    .ok()?;
    let key = Record::read(&empty, empty.len(), None).ok()?.key;
    let bytes = load(key)?;
    let record = Record::read(&bytes, bytes.len(), Some(key)).ok()?;
    let full = record.recognized().ok()??.outcome == Recognition::Full;
    full.then_some(bytes)
}

/// One recognized line and the box around it, in pixels of the drawing it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadLine {
    pub text: String,
    pub rect: [u32; 4],
    /// It begins with the rest of the word the line before broke off.
    pub goes_on: bool,
}

/// Every line text recognition read in a PDF or a picture, by page number, with no more than `most` bytes of
/// text. Nothing when the pages were drawn by another rule than this program's.
pub fn read_lines(
    served: &Record<'_>,
    kind: &str,
    most: usize,
    mut load: impl FnMut(&[u8]) -> Option<Vec<u8>>,
) -> BTreeMap<u32, Vec<ReadLine>> {
    let mut pages = BTreeMap::new();
    let Ok(Some(composition)) = served.composition() else {
        return pages;
    };
    if composition.maker.drawing != crate::scan_model::drawing(kind) {
        return pages;
    }
    let mut size = 0;
    for (number, source) in &composition.sources.pages {
        let (Ok(number), PageSource::Pixels(pixels)) = (number.parse(), source) else {
            continue;
        };
        let lines = reading(served, &composition, pixels, &mut load)
            .and_then(|bytes| lines_of(&bytes))
            .unwrap_or_default();
        size += lines.iter().map(|line| line.text.len()).sum::<usize>();
        if size > most {
            break;
        }
        if !lines.is_empty() {
            pages.insert(number, lines);
        }
    }
    pages
}

fn lines_of(bytes: &[u8]) -> Option<Vec<ReadLine>> {
    let record = Record::read(bytes, bytes.len(), None).ok()?;
    let part = |name| Some(record.parts.iter().find(|p| p.name == name)?.bytes);
    let (text, rows) = (std::str::from_utf8(part("text")?).ok()?, part("lines")?);
    let (texts, corners): (Vec<&str>, _) = (text.lines().collect(), reading::corners(rows)?);
    if corners.len() != texts.len() {
        return None;
    }
    let order = reading::follow(&texts, &corners, reading::columns_in(record.maker));
    let lines = order.into_iter().map(|next| {
        let mut rect = [u32::MAX, u32::MAX, 0, 0];
        for [x, y] in corners[next.line] {
            rect = [
                rect[0].min(x),
                rect[1].min(y),
                rect[2].max(x),
                rect[3].max(y),
            ];
        }
        ReadLine {
            text: texts[next.line].into(),
            rect,
            goes_on: next.goes_on,
        }
    });
    Some(
        lines
            .filter(|l| !l.text.trim().is_empty() && l.rect[0] < l.rect[2] && l.rect[1] < l.rect[3])
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_recognition_of_the_exact_pages_gives_lines()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::{
            decide::{pixel_hash, recognized_bytes},
            drawing::Pixels,
            runner::Line,
            scan_model,
        };
        use jsr_record::{Composed, Sources};
        let image = Pixels {
            width: 15,
            height: 12,
            gray: vec![230; 180],
            notes: String::new(),
        };
        let fp = [8; 32];
        let hash = pixel_hash(&image);
        let model = scan_model::maker();
        let geometry = [[1., 2.], [13., 2.], [13., 8.], [1., 8.]];
        let recognized = recognized_bytes(
            fp,
            &hash,
            &model,
            &[Line {
                text: "repeated".into(),
                corners: geometry,
                confidence: 0.99,
            }],
        )?;
        let maker = Composed::new("pdf 4-e5.7", &scan_model::drawing("pdf"), &model);
        let sources = Sources {
            reader: [7; 32],
            cheap: false,
            pages: vec![("2".into(), PageSource::Pixels(hash))],
        };
        let parts = std::collections::BTreeMap::from([
            ("marks".into(), b"0 page 1\n9 page 2\n".to_vec()),
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), b"repeated\nrepeated\n".to_vec()),
        ]);
        let bytes = maker.encode(fp, 100, &sources, &parts)?;
        let rec = Record::read(&bytes, bytes.len(), None)?;
        let exact = |key: &[u8]| {
            (Record::read(&recognized, recognized.len(), Some(key)).is_ok())
                .then(|| recognized.clone())
        };
        // For the view of the whole file: every line of the pages that were recognized.
        let read = read_lines(&rec, "pdf", 1000, |key| exact(key));
        assert_eq!(read.len(), 1);
        assert_eq!(
            read[&2],
            [ReadLine {
                text: "repeated".into(),
                rect: [1, 2, 13, 8],
                goes_on: false
            }]
        );
        assert!(read_lines(&rec, "pdf", 3, |key| exact(key)).is_empty());
        assert!(read_lines(&rec, "pdf", 1000, |_| None).is_empty());
        let other = recognized_bytes(
            [1; 32],
            &hash,
            &model,
            &[Line {
                text: "repeated".into(),
                corners: geometry,
                confidence: 0.99,
            }],
        )?;
        assert!(read_lines(&rec, "pdf", 1000, |_| Some(other.clone())).is_empty());
        Ok(())
    }
}
