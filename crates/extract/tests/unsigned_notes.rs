use jsr_extract::{Kind, Limits, extract_stream};
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};
fn read(name: &str, bytes: &[u8]) -> Result<jsr_extract::Extracted, String> {
    let k = Kind::of(Path::new(name)).ok_or_else(|| format!("{name} has no reader"))?;
    extract_stream(
        Cursor::new(bytes),
        k,
        &Limits::default(),
        Instant::now() + Duration::from_secs(2),
    )
    .map_err(|e| e.reason)
}
#[test]
fn a_personal_note_with_no_suffix_is_still_its_own_text() -> Result<(), String> {
    let s = "Lampion über der Brücke.\nTake the violet blanket.\n";
    assert_eq!(read("Wandplan", s.as_bytes())?.text, s);
    let mut sixteen = vec![0xff, 0xfe];
    sixteen.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(read("Autumn List", &sixteen)?.text, s);
    let other = read(
        "No suffix",
        include_bytes!("../../pictures/tests/data/color.png"),
    )?;
    assert_eq!(other.outcome, "no-text");
    assert!(other.warnings.iter().any(|w| w.contains("filename only")));
    let armor = read(
        "Envelope",
        b"-----BEGIN EXAMPLE-----\nU2FtcGxl\n-----END EXAMPLE-----",
    )?;
    assert!(armor.text.is_empty());
    assert_eq!(Kind::of(Path::new(".unlisted")), None);
    assert_eq!(Kind::of(Path::new("README")), Some(Kind::Text));
    assert_eq!(Kind::of(Path::new("Unknown.zzz")), None);
    Ok(())
}
