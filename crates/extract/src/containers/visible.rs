//! Exercise the public reader, including dispatch that used to read these attachments as text.
use crate::{Extracted, Kind, Limits, extract_stream};
use std::io::Cursor;
use std::time::{Duration, Instant};

fn read(kind: Kind, bytes: &[u8]) -> Result<Extracted, String> {
    extract_stream(
        Cursor::new(bytes),
        kind,
        &Limits::default(),
        Instant::now() + Duration::from_secs(3),
    )
    .map_err(|e| e.reason)
}

fn attached(name: &str, ty: &str, bytes: &[u8]) -> Result<String, String> {
    let head =
        format!("Content-Type: {ty}\r\nContent-Disposition: attachment; filename={name}\r\n\r\n");
    Ok(read(Kind::Mail, &[head.as_bytes(), bytes].concat())?.text)
}

#[test]
fn remembered_invitation_details_survive_a_plain_attachment() -> Result<(), String> {
    let events = concat!(
        "BEGIN:VCALENDAR\r\nPRODID:Hiddenproduct\r\nBEGIN:VEVENT\r\n",
        "SUMMARY:Quarryside walk\r\nLOCATION:River\r\n bank\r\n",
        "ORGANIZER;cn=\"Beatrice: Dale; West\";DIR=\"ldap://Hiddenhost\":mailto:orchid@example.invalid\r\n",
        "attendee;CN=Mag\r\n\tnus;PARTSTAT=ACCEPTED:mailto:jasper@example.invalid\r\n",
        "ATTENDEE;CN=April\\, Lane;SENT-BY=\"mailto:proxy@example.invalid\":mailto:hazel@example.invalid\r\n",
        "DTSTART;TZID=Europe/Berlin:20261222T110000\r\nURL:https://azurite.invalid/\r\n",
        "UID:Hiddenid\r\nDTSTAMP:19980304T111111Z\r\nBEGIN:VALARM\r\n",
        "ATTENDEE;CN=Hiddenname:mailto:Hiddenuser@example.invalid\r\n",
        "DESCRIPTION:Hiddenalarm\r\nEND:VALARM\r\nEND:VEVENT\r\n",
        "BEGIN:VTODO\r\nCONTACT:Coral\\, Green\r\nCOMMENT:With saffron\r\n",
        "RESOURCES:Projector,Screen\r\nSTATUS:IN-PROCESS\r\nEND:VTODO\r\n",
        "BEGIN:VTIMEZONE\r\nBEGIN:STANDARD\r\nCOMMENT:Hiddenzone\r\n",
        "END:STANDARD\r\nEND:VTIMEZONE\r\nEND:VCALENDAR\r\n"
    );
    let doc = read(Kind::Calendar, events.as_bytes())?;
    assert_eq!(doc.title, None);
    let text = attached("invite.ics", "text/plain", events.as_bytes())?;
    assert_eq!(text, format!("invite.ics\n{}", doc.text));
    for part in [
        "Quarryside",
        "Riverbank",
        "Beatrice: Dale; West",
        "orchid@example.invalid",
        "Magnus",
        "jasper@example.invalid",
        "April, Lane",
        "hazel@example.invalid",
        "proxy@example.invalid",
        "ACCEPTED",
        "20261222T110000",
        "2026-12-22 11:00",
        "Europe/Berlin",
        "https://azurite.invalid/",
        "Coral, Green",
        "With saffron",
        "Projector",
        "Screen",
        "IN-PROCESS",
    ] {
        assert!(text.contains(part), "missing {part} in {text}");
    }
    assert!(!text.contains("Hidden") && !text.contains("19980304"));
    Ok(())
}

#[test]
fn address_book_links_labels_and_related_people_survive() -> Result<(), String> {
    let cards = concat!(
        "BEGIN:VCARD\nFN:Marina Goldsmith\nitem1.url:https://azur\n ite.example.invalid/\n",
        "EMAIL:marina@example.invalid\nTEL;TYPE=cell:tel:+46-12345\n",
        "ADR;LABEL=\"Town hall; door: north\\nMaple\":;;Oak Road;Salzburg;;;\n",
        "NOTE:Bring tea\\; milk\\, too\nCATEGORIES:Bowling,Writing\n",
        "ANNIVERSARY:20130508\nIMPP:xmpp:seaside@example.invalid\n",
        "RELATED;TYPE=friend;VALUE=text:Marigold\nMEMBER:mailto:sky@example.invalid\n",
        "PHOTO:data:image/jpeg;base64,Hiddenphoto\nKEY:Hiddenkey\nUID:Hiddenid\n",
        "URL:data:text/plain;base64,Hiddenpage\nTEL;ENCODING=b:Hiddentelephone\n",
        "END:VCARD\nBEGIN:VCARD\nFN:Ingrid\nBDAY:19990102\nEND:VCARD\n"
    );
    let text = attached("card.vcf", "text/plain", cards.as_bytes())?;
    for part in [
        "Marina Goldsmith",
        "https://azurite.example.invalid/",
        "marina@example.invalid",
        "+46-12345",
        "Town hall; door: north\nMaple",
        "Oak Road Salzburg",
        "Bring tea; milk, too",
        "Bowling Writing",
        "2013-05-08",
        "seaside@example.invalid",
        "Marigold",
        "sky@example.invalid",
        "Ingrid",
        "1999-01-02",
    ] {
        assert!(text.contains(part), "missing {part} in {text}");
    }
    assert!(!text.contains("Hidden"));
    Ok(())
}

#[test]
fn attachment_charsets_still_decode_text_and_json() -> Result<(), String> {
    let ty = "text/plain; charset=windows-1252";
    assert!(attached("a.vcf", ty, b"BEGIN:VCARD\r\nFN:Andr\xe9\r\nEND:VCARD")?.contains("André"));
    let data = b"{\"nbformat\":4,\"cells\":[{\"cell_type\":\"markdown\",\"source\":\"Caf\xe9\"}]}";
    assert!(attached("a.ipynb", "application/json; charset=windows-1252", data)?.contains("Café"));
    assert!(attached("notes", ty, b"Cr\xe8me")?.contains("Crème"));
    Ok(())
}

#[test]
fn saved_page_retains_its_subject_even_in_mail() -> Result<(), String> {
    let page = b"Subject: =?utf-8?Q?Garden_supper?=\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Redwood</p><script>Hidden</script>";
    let text = attached("walk.mht", "text/plain", page)?;
    assert!(
        text.contains("Garden supper") && text.contains("Redwood"),
        "{text}"
    );
    assert!(!text.contains("Hidden"));
    Ok(())
}

#[test]
fn notebook_source_in_valid_json_survives_without_raw_json() -> Result<(), String> {
    let data = br#"{"nbformat":4,"cells":[{"cell_type":"m\u0061rkdown","source":["Sapphire"]},{"cell_type":"code","metadata":{"jupyter":{"source_hidden":true}},"source":"Hidden"}]}"#;
    let text = attached("book.ipynb", "application/json", data)?;
    assert_eq!(text, "book.ipynb\nSapphire");
    Ok(())
}

#[test]
fn worksheet_sources_survive_without_execution_results() -> Result<(), String> {
    let data = br#"{"nbformat":3,"worksheets":[{"cells":[{"cell_type":"heading","source":"Sapphire"}]},{"cells":[{"cell_type":"code","input":["blue = ","42"],"outputs":[{"text":"Hidden"}]},{"cell_type":"markdown","source":"Copper"}]}]}"#;
    let text = attached("book.ipynb", "text/plain", data)?;
    assert_eq!(text, "book.ipynb\nSapphire\nblue = 42\nCopper");
    Ok(())
}

#[test]
fn only_a_bare_pointer_yields_to_a_short_visible_alternative() -> Result<(), String> {
    let body = |plain: &str, rich: &str| {
        let msg = format!(
            "Content-Type: multipart/alternative; boundary=edge\r\n\r\n--edge\r\nContent-Type: text/plain\r\n\r\n{plain}\r\n--edge\r\nContent-Type: text/html\r\n\r\n{rich}\r\n--edge--\r\n"
        );
        read(Kind::Mail, msg.as_bytes()).map(|doc| doc.text)
    };
    let pointer = "Please view the HTML version of this message.";
    let gate = "<p>Gate: Silvergrove.</p>";
    for plain in [
        "Gate: Copper.",
        "Gate: Copper. Please view the HTML version of this message.",
        "Please view the HTML version at 11:00.",
        "Do not view the HTML version.",
        "Please view the HTML version?",
        "See the HTML version for Maple details.",
        "Please view the HTML version + €.",
    ] {
        assert_eq!(body(plain, gate)?.trim(), plain);
    }
    for rich in [
        "<p>Gate Gate</p>",
        "<p>Gate</p>",
        "<p hidden>Gate: Silvergrove.</p>",
        "<p style=\"display:none\">Gate: Silvergrove.</p>",
        "<p>HTML Gate</p>",
    ] {
        assert_eq!(body(pointer, rich)?.trim(), pointer);
    }
    assert_eq!(body(pointer, gate)?.trim(), "Gate: Silvergrove.");
    Ok(())
}

#[test]
fn saved_page_keeps_its_address_without_subresource_addresses() -> Result<(), String> {
    let page = concat!(
        "Content-Type: multipart/related; boundary=edge\r\n\r\n",
        "--edge\r\nContent-Type: text/html\r\n",
        "Content-Location: https://frostlake.invalid/plan\r\n\r\n<p>Map</p>\r\n",
        "--edge\r\nContent-Type: text/css\r\n",
        "Content-Location: https://hidden.invalid/theme\r\n\r\nbody {}\r\n--edge--\r\n"
    );
    let text = attached("walk.mhtml", "text/plain", page.as_bytes())?;
    assert!(text.contains("https://frostlake.invalid/plan") && !text.contains("hidden"));
    let snapshot = b"Snapshot-Content-Location: https://market.invalid/garden\r\nContent-Type: text/html\r\n\r\n<p>Plan</p>";
    assert!(
        read(Kind::WebArchive, snapshot)?
            .text
            .contains("market.invalid")
    );
    Ok(())
}

#[test]
fn names_are_text_even_when_they_look_like_a_uri() -> Result<(), String> {
    let events = concat!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\n",
        "ATTENDEE;CN=\"Data: Brighton\":urn:uuid:Privateidentifier\n",
        "ATTACH;FILENAME=Rosegarden.pdf:https://example.invalid/Sequoia.pdf\n",
        "ATTACH;VALUE=BINARY;ENCODING=BASE64:Privatecontent\n",
        "ATTACH:data:image/png;base64,Privatephoto\n",
        "END:VEVENT\nEND:VCALENDAR\n"
    );
    let text = attached("walk.ics", "text/plain", events.as_bytes())?;
    for part in ["Data: Brighton", "Rosegarden.pdf", "Sequoia.pdf"] {
        assert!(text.contains(part), "missing {part} in {text}");
    }
    assert!(!text.contains("Private"));
    Ok(())
}

#[test]
fn old_contact_telephone_labels_stay_with_the_number() -> Result<(), String> {
    let source = concat!(
        "BEGIN:VCARD\r\nVERSION:2.1\r\nFN:Orchid Vale\r\n",
        "TEL;HOME;voice:202-555-0118\r\nTEL;WORK;FAX:202-555-0146\r\n",
        "TEL:202-555-0162\r\nEND:VCARD\r\n",
    );
    let expected = "Orchid Vale\nHOME\nvoice\n202-555-0118\nWORK\nFAX\n202-555-0146\n202-555-0162";
    assert_eq!(read(Kind::Contact, source.as_bytes())?.text, expected);
    // An attached contact reads as before, so mails and archives holding one keep their maker.
    assert_eq!(
        attached("desk.vcf", "text/vcard", source.as_bytes())?,
        "desk.vcf\nOrchid Vale\n202-555-0118\n202-555-0146\n202-555-0162"
    );
    let modern = source
        .replace("TEL;HOME;voice", "TEL;TYPE=HOME;TYPE=voice")
        .replace("TEL;WORK;FAX", "TEL;TYPE=WORK;TYPE=FAX");
    assert_eq!(read(Kind::Contact, modern.as_bytes())?.text, expected);
    Ok(())
}
