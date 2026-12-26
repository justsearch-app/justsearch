//! Location is non-searchable source context, not a calendar interpretation.
use jsr_extract::{Kind, Limits, extract_stream};
use std::io::Cursor;
use std::time::{Duration, Instant};

fn read(fields: &str, max_chars: usize) -> Result<jsr_extract::Extracted, String> {
    let source = format!(
        "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\n{fields}\nEND:VEVENT\nEND:VCALENDAR\n"
    );
    extract_stream(
        Cursor::new(source),
        Kind::Calendar,
        &Limits {
            max_chars,
            ..Limits::default()
        },
        Instant::now() + Duration::from_secs(2),
    )
    .map_err(|e| e.reason)
}

#[test]
fn same_saved_words_opposite_real_venues() -> Result<(), String> {
    let a = read("LOCATION:Glasshouse\nDESCRIPTION:Old barn", 500)?;
    let b = read("DESCRIPTION:Glasshouse\nLOCATION:Old barn", 500)?;
    assert_eq!(a.text, b.text);
    assert_eq!(a.text, "Glasshouse\nOld barn");
    assert_eq!(a.event_location.as_deref(), Some("Glasshouse"));
    assert_eq!(b.event_location.as_deref(), Some("Old barn"));
    Ok(())
}

#[test]
fn a_complete_single_field_keeps_its_own_text() -> Result<(), String> {
    let r = read(
        "STATUS:CANCELLED\nLOCATION;LANGUAGE=de:Käse\\, Tische\n n\\nLocation: downstairs\nDESCRIPTION:Work tables",
        500,
    )?;
    assert_eq!(
        r.event_location.as_deref(),
        Some("Käse, Tischen\nLocation: downstairs")
    );
    Ok(())
}

#[test]
fn no_global_or_inferred_venue() -> Result<(), String> {
    for s in [
        "DESCRIPTION:Location: Glasshouse",
        "LOCATION:",
        "LOCATION:Glasshouse\nLOCATION:Old barn",
        "LOCATION:Glasshouse\nLOCATION:",
        "BEGIN:VALARM\nLOCATION:Glasshouse\nEND:VALARM",
        "LOCATION;VALUE=URI:https://venue.example.invalid",
        "LOCATION:Glasshouse\nEND:VEVENT\nBEGIN:VEVENT\nLOCATION:Old barn",
        "LOCATION:Glasshouse\nEND:VEVENT\nBEGIN:VEVENT\nRECURRENCE-ID:20260609\nSUMMARY:Exception",
    ] {
        assert!(read(s, 500)?.event_location.is_none(), "{s}");
    }
    assert!(
        read(
            "LOCATION:Glasshouse\nDESCRIPTION:Two complete sentences",
            12
        )?
        .event_location
        .is_none()
    );
    assert!(
        read(&format!("LOCATION:{}", "a".repeat(513)), 700)?
            .event_location
            .is_none()
    );
    Ok(())
}

#[test]
fn only_the_standalone_calendar_maker_changes() {
    assert_eq!(Kind::Calendar.maker(), "calendar 4-l1");
    assert_eq!(Kind::Calendar.embedded(), "calendar 4");
    // Contact 5 (old telephone labels) is also a top-level change only.
    assert_eq!(Kind::Contact.embedded(), "contact 4");
}
