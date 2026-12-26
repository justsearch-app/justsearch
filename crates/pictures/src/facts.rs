//! What a camera wrote into a photo: when it was taken and where.
use crate::{Error, Kind, exif, formats, heif, kind, webp};

/// A camera's own notes. Neither is guessed: a file without them has none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shot {
    /// The moment the picture was taken, by the camera's clock.
    pub taken: Option<Taken>,
    /// Degrees north and east.
    pub position: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// The larger notes some cameras write are thumbnails and maker data.
const MAX_WEBP_EXIF: usize = 4 << 20;

/// The notes of a picture of any kind this crate reads. Damaged notes are no notes.
pub fn shot(bytes: &[u8]) -> Result<Shot, Error> {
    Ok(match kind(bytes)? {
        Kind::Jpeg => formats::jpeg_header(bytes)?
            .exif()
            .map(|notes| read(notes))
            .unwrap_or_default(),
        Kind::Png => png_notes(bytes).map(read).unwrap_or_default(),
        Kind::Tiff => read(bytes),
        Kind::Webp => {
            let mut decoder = webp::header(bytes)?;
            decoder.set_memory_limit(MAX_WEBP_EXIF);
            decoder
                .exif_metadata()
                .ok()
                .flatten()
                .map(|notes| read(notes.strip_prefix(b"Exif\0\0").unwrap_or(&notes)))
                .unwrap_or_default()
        }
        Kind::Heif if crate::plant("photo-heic-notes-unread") => Shot::default(),
        Kind::Heif => heif::exif(bytes)
            .ok()
            .flatten()
            .map(|notes| read(&notes))
            .unwrap_or_default(),
        Kind::Plain => Shot::default(),
    })
}

/// The notes stand in a part of their own, before the picture or after it.
/// Only the lengths of the parts are followed, so nothing is unpacked.
fn png_notes(bytes: &[u8]) -> Option<&[u8]> {
    let mut rest = bytes.get(8..)?;
    loop {
        let (length, after) = rest.split_first_chunk()?;
        let (name, after) = after.split_first_chunk()?;
        let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
        match name {
            b"eXIf" => return after.get(..length),
            b"IDAT" if crate::plant("photo-png-notes-behind-the-picture") => return None,
            b"IEND" => return None,
            // Four bytes that check the part stand behind it.
            _ => rest = after.get(length.checked_add(4)?..)?,
        }
    }
}

/// The notes of one EXIF block.
fn read(bytes: &[u8]) -> Shot {
    let Some(block) = exif::Block::open(bytes) else {
        return Shot::default();
    };
    let own = |tag, wanted| {
        let field = block.first()?.find(|field| field.tag == tag)?;
        block.directory(block.long_of(&field).filter(|_| field.kind == wanted)?)
    };
    // The directory of the exposure, and the directory of the position.
    let taken = own(0x8769, 4)
        .and_then(|mut fields| fields.find(|field| field.tag == 0x9003))
        // Only the moment of exposure (DateTimeOriginal): editors and
        // scanners write the other two dates.
        .and_then(|field| block.words_of(&field))
        .and_then(moment);
    let position = own(0x8825, 4).and_then(|fields| {
        let fields: Vec<_> = fields.collect();
        let field = |tag| fields.iter().find(|field| field.tag == tag);
        let text = |tag| field(tag).and_then(|field| block.words_of(field));
        // A receiver without a fix writes its last position, marked void.
        if text(9).is_some_and(|status| status.starts_with(b"V")) && !crate::plant("photo-void-fix")
        {
            return None;
        }
        let degrees = |reference, value, limit: f64, positive: u8, negative: u8| {
            let [d, m, s] = block.three_of(field(value)?)?;
            let degrees = d + m / 60.0 + s / 3600.0;
            let sign = match *text(reference)?.first()? {
                b if b == positive => 1.0,
                b if b == negative && !crate::plant("photo-west-is-east") => -1.0,
                b if b == negative => 1.0,
                _ => return None,
            };
            (d >= 0.0 && m >= 0.0 && s >= 0.0 && degrees <= limit).then_some(sign * degrees)
        };
        Some((
            degrees(1, 2, 90.0, b'N', b'S')?,
            degrees(3, 4, 180.0, b'E', b'W')?,
        ))
    });
    Shot { taken, position }
}

/// "2023:10:14 12:33:05". A camera whose clock was never set starts its
/// first year at midnight; that moment, to the second, is no date.
fn moment(text: &[u8]) -> Option<Taken> {
    let number = |from: usize, len: usize| {
        text.get(from..from + len)?.iter().try_fold(0u16, |n, b| {
            b.is_ascii_digit().then(|| n * 10 + u16::from(b - b'0'))
        })
    };
    let between = |at: usize, marks: &[u8]| text.get(at).is_some_and(|b| marks.contains(b));
    if !between(4, b":-/") || !between(7, b":-/") || !between(10, b" T") {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 2)? as u8, number(8, 2)? as u8);
    let (hour, minute) = (number(11, 2)? as u8, number(14, 2)? as u8);
    let length = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let unset = (month, day, hour, minute) == (1, 1, 0, 0) && number(17, 2).unwrap_or(0) == 0;
    ((1990..=2100).contains(&year)
        && (1..=12).contains(&month)
        && (1..=length).contains(&day)
        && hour < 24
        && minute < 60
        && !unset)
        .then_some(Taken {
            year,
            month,
            day,
            hour,
            minute,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Field = (u16, u16, Vec<u8>);

    /// An EXIF block with the given fields in its three directories.
    fn block(little: bool, exposure: &[Field], place: &[Field]) -> Vec<u8> {
        let short = |n: u16| {
            if little {
                n.to_le_bytes()
            } else {
                n.to_be_bytes()
            }
        };
        let long = |n: u32| {
            if little {
                n.to_le_bytes()
            } else {
                n.to_be_bytes()
            }
        };
        let mut out = if little {
            b"II".to_vec()
        } else {
            b"MM".to_vec()
        };
        out.extend(short(42));
        out.extend(long(8));
        let directory = |start: usize, fields: &[Field]| {
            let mut head = short(fields.len() as u16).to_vec();
            let mut rest: Vec<u8> = Vec::new();
            for (tag, kind, value) in fields {
                let unit = match kind {
                    5 => 8,
                    4 => 4,
                    _ => 1,
                };
                head.extend(short(*tag));
                head.extend(short(*kind));
                head.extend(long((value.len() / unit) as u32));
                if value.len() <= 4 {
                    let mut value = value.clone();
                    value.resize(4, 0);
                    head.extend(value);
                } else {
                    let at = start + 2 + fields.len() * 12 + 4 + rest.len();
                    head.extend(long(at as u32));
                    rest.extend(value);
                }
            }
            head.extend(long(0));
            head.extend(rest);
            head
        };
        let own = 8 + 2 + 2 * 12 + 4;
        let first = directory(own, exposure);
        let second = directory(own + first.len(), place);
        out.extend(directory(
            8,
            &[
                (0x8769, 4, long(own as u32).to_vec()),
                (0x8825, 4, long((own + first.len()) as u32).to_vec()),
            ],
        ));
        out.extend(first);
        out.extend(second);
        out
    }

    fn angle(little: bool, parts: [(u32, u32); 3]) -> Vec<u8> {
        parts
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .flat_map(|n| {
                if little {
                    n.to_le_bytes()
                } else {
                    n.to_be_bytes()
                }
            })
            .collect()
    }

    fn lisbon(little: bool, status: &[u8]) -> Vec<Field> {
        vec![
            (1, 2, b"N\0".to_vec()),
            (2, 5, angle(little, [(38, 1), (42, 1), (4968, 100)])),
            (3, 2, b"W\0".to_vec()),
            (4, 5, angle(little, [(9, 1), (8, 1), (0, 1)])),
            (9, 2, status.to_vec()),
        ]
    }

    #[test]
    fn the_exposure_and_its_place_are_read_in_both_byte_orders() {
        for little in [true, false] {
            let exposure = [
                (0x9003, 2, b"2023:10:14 12:33:05\0".to_vec()),
                (0x9004, 2, b"2024:01:02 03:04:05\0".to_vec()),
            ];
            let shot = read(&block(little, &exposure, &lisbon(little, b"A\0")));
            assert_eq!(
                shot.taken,
                Some(Taken {
                    year: 2023,
                    month: 10,
                    day: 14,
                    hour: 12,
                    minute: 33
                })
            );
            let (north, east) = shot.position.unwrap();
            assert!((north - 38.7138).abs() < 1e-3 && (east + 9.1333).abs() < 1e-3);
        }
    }

    #[test]
    fn an_iphone_photo_tells_its_day_and_place() {
        let exposure = [(0x9003, 2, b"2023:10:14 12:33:05\0".to_vec())];
        let notes = block(false, &exposure, &lisbon(false, b"A\0"));
        let stored = [&[0, 0, 0, 6][..], b"Exif\0\0", &notes].concat();
        let photo = crate::heif::tests::photo(&[&stored], Some(1));
        let shot = shot(&photo).unwrap();
        assert_eq!(shot, read(&notes));
        assert!(shot.taken.is_some() && shot.position.is_some());
    }

    #[test]
    fn a_png_tells_its_day_and_place_wherever_its_notes_stand() {
        let exposure = [(0x9003, 2, b"2023:10:14 12:33:05\0".to_vec())];
        let notes = block(false, &exposure, &lisbon(false, b"A\0"));
        let photo = include_bytes!("../tests/data/color.png");
        assert_eq!(shot(photo).unwrap(), Shot::default());
        let part = [
            &(notes.len() as u32).to_be_bytes()[..],
            b"eXIf",
            &notes,
            &[0; 4],
        ]
        .concat();
        // Behind the header of 25 bytes, and before the end of 12.
        for at in [8 + 25, photo.len() - 12] {
            let with = [&photo[..at], &part, &photo[at..]].concat();
            let told = shot(&with).unwrap();
            assert_eq!(told, read(&notes), "{at}");
            assert!(told.taken.is_some() && told.position.is_some());
            for end in 8..with.len() {
                png_notes(&with[..end]);
            }
        }
        let endless = [&photo[..8 + 25], &[0xff; 4], b"eXIf", &notes].concat();
        assert_eq!(png_notes(&endless), None);
    }

    #[test]
    fn a_void_fix_and_a_scan_date_are_not_used() {
        let digitized = [(0x9004, 2, b"2024:01:02 03:04:05\0".to_vec())];
        let shot = read(&block(true, &digitized, &lisbon(true, b"V\0")));
        assert_eq!(shot, Shot::default());
    }

    #[test]
    fn only_a_possible_moment_is_one() {
        for (text, held) in [
            ("2023:10:14 12:33:05", true),
            ("2024-02-29T23:59:59", true),
            ("2023:01:01 00:03:10", true),
            ("2023:02:29 12:00:00", false),
            ("2000:01:01 00:00:00", false),
            ("0000:00:00 00:00:00", false),
            ("1980:01:01 10:00:00", false),
            ("2023:10:14", false),
            ("    :  :     :  :  ", false),
            ("2023:13:14 12:33:05", false),
        ] {
            assert_eq!(moment(text.as_bytes()).is_some(), held, "{text}");
        }
    }

    #[test]
    fn damaged_blocks_are_no_notes() {
        let exposure = [(0x9003, 2, b"2023:10:14 12:33:05\0".to_vec())];
        let whole = block(true, &exposure, &lisbon(true, b"A\0"));
        for end in 0..whole.len() {
            read(&whole[..end]);
        }
        for at in 0..whole.len() {
            for bits in [0x01, 0x80, 0xff] {
                let mut bent = whole.clone();
                bent[at] ^= bits;
                read(&bent);
            }
        }
        // Zero as a divisor, and a direction that is none.
        let mut place = lisbon(true, b"A\0");
        place[1].2 = angle(true, [(38, 0), (42, 1), (0, 0)]);
        assert_eq!(read(&block(true, &[], &place)).position, None);
        let mut place = lisbon(true, b"A\0");
        place[2].2 = b"X\0".to_vec();
        assert_eq!(read(&block(true, &[], &place)).position, None);
    }
}
