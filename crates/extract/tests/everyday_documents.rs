use jsr_extract::{Extracted, Kind, Limits, extract_stream};
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};

fn read(name: &str, body: &[u8], chars: usize) -> Result<Extracted, String> {
    let kind = Kind::of(Path::new(name)).ok_or_else(|| format!("{name} has no reader"))?;
    extract_stream(
        Cursor::new(body),
        kind,
        &Limits {
            max_chars: chars,
            ..Limits::default()
        },
        Instant::now() + Duration::from_secs(2),
    )
    .map_err(|e| e.reason)
}

#[test]
fn calendar_printed_event_values_keep_their_folded_text_and_not_the_alarm() -> Result<(), String> {
    let body = concat!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\n",
        "SUMMARY:Repair morning\r\nLOCATION:Walnut work\r\n shop\\, west side\r\n",
        "DESCRIPTION:Bring a hat\\nUse the iron gate\\; not the porch.\r\n",
        "DTSTART;TZID=Europe/Berlin:20260310T090000\r\nUID:private-keyword\r\n",
        "BEGIN:VALARM\r\nDESCRIPTION:granite marbles\r\nEND:VALARM\r\n",
        "END:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    let r = read("Woodwork.ICS", body.as_bytes(), 800)?;
    assert_eq!(r.title.as_deref(), Some("Repair morning"));
    assert!(r.text.contains("Walnut workshop, west side"));
    assert!(
        r.text
            .contains("Bring a hat\nUse the iron gate; not the porch.")
    );
    assert!(r.text.contains("20260310T090000"));
    assert!(
        !r.text.contains("granite")
            && !r.text.contains("private-keyword")
            && !r.text.contains("BEGIN:")
    );
    let short = read("Woodwork.ics", body.as_bytes(), 8)?;
    assert_eq!(short.outcome, "cut chars");
    assert_eq!(short.text.chars().count(), 8);
    assert!(read("Wrong.ics", b"A name does not make this a calendar", 400).is_err());
    Ok(())
}

#[test]
fn contacts_show_unfolded_names_visible_details_and_no_embedded_photo() -> Result<(), String> {
    let body = concat!(
        "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Lucía Rivera\r\n",
        "N:Rivera;Lucía;;;\r\nitem1.ORG:Willow Studio;North Loom\r\n",
        "ADR;TYPE=\"work;ENCODING=B:front\":;;22 Oak Road;Salzburg;;;\r\nNOTE:Ask for the folded ",
        "\r\n map\\, not the list.\r\nPHOTO;ENCODING=b:Z3Jhbml0ZQ==\r\n",
        "END:VCARD\r\nBEGIN:VCARD\r\nVERSION:4.0\r\nFN:Imani Rice\r\nEND:VCARD\r\n"
    );
    let r = read("People.vcf", body.as_bytes(), 800)?;
    assert!(
        r.text.contains("Lucía Rivera")
            && r.text.contains("Willow Studio")
            && r.text.contains("North Loom")
    );
    assert!(
        r.text.contains("22 Oak Road")
            && r.text.contains("Salzburg")
            && r.text.contains("folded map, not the list.")
    );
    assert!(
        r.text.contains("Imani Rice")
            && !r.text.contains("Z3Jhbml0")
            && !r.text.contains("ENCODING")
    );
    assert!(
        r.title.is_none(),
        "two people must not masquerade as one person"
    );
    assert!(read("Wrong.vcf", b"BEGIN:VCALENDAR\nEND:VCALENDAR", 400).is_err());
    Ok(())
}
