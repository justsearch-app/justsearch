use jsr_extract::{Kind, Limits, extract_stream};
use std::io::Cursor;
use std::time::{Duration, Instant};

fn read(kind: Kind, body: &str) -> Result<String, String> {
    extract_stream(
        Cursor::new(body.as_bytes()),
        kind,
        &Limits::default(),
        Instant::now() + Duration::from_secs(3),
    )
    .map(|d| d.text)
    .map_err(|e| e.reason)
}

#[test]
fn unfamiliar_properties_and_parameters_survive_but_payloads_do_not() -> Result<(), String> {
    for (kind, root) in [(Kind::Contact, "VCARD"), (Kind::Calendar, "VCALENDAR")] {
        let source = format!(
            "BEGIN:{root}\nPRODID:Hiddenproduct\nUID:Hiddenid\nREV:Hiddentime\nX-WELCOME:Kingfisher\nitem2.X-FIELD-WITH-A-VERY-LONG-EXTENSION-NAME;X-DETAIL=\"Sage; garden: west\":Cardamom\nBIRTHPLACE:Malvern\nCONFERENCE;LABEL=Custard:https://example.invalid\nX-IMAGE:data:image/png;base64,Hiddenpixels\nX-WILDCARD;ENCODING=b:Hiddensound\nATTACH;FILENAME=Nutmeg.pdf;VALUE=BINARY;ENCODING=BASE64:Hiddenbytes\nBEGIN:X-ROOM\nX-LOCAL:Peony\nEND:X-ROOM\nEND:{root}\n"
        );
        let text = read(kind, &source)?;
        for value in [
            "Kingfisher",
            "Sage; garden: west",
            "Cardamom",
            "Malvern",
            "Custard",
            "Nutmeg.pdf",
            "Peony",
        ] {
            assert!(text.contains(value), "{value} missing in {text}");
        }
        assert!(!text.contains("Hidden"), "{text}");
    }
    Ok(())
}

#[test]
fn source_belongs_to_the_writer_for_every_cell_type() -> Result<(), String> {
    for ty in ["raw", "markdown", "future", "html"] {
        let cells = format!(
            r#"[{{"cell_type":"{ty}","source":["Wheatfield ","market"],"outputs":[{{"text":"Hidden"}}],"execution_count":54321,"attachments":{{"pic":{{"image/png":"Hidden"}}}}}}]"#
        );
        for doc in [
            format!(r#"{{"nbformat":4,"cells":{cells}}}"#),
            format!(r#"{{"nbformat":3,"worksheets":[{{"cells":{cells}}}]}}"#),
            format!(r#"{{"nbformat":2,"worksheets":[{{"cells":{cells}}}]}}"#),
        ] {
            let text = read(Kind::Notebook, &doc)?;
            assert_eq!(text, "Wheatfield market", "{doc}");
        }
    }
    Ok(())
}

#[test]
fn archive_and_selected_page_can_have_distinct_addresses() -> Result<(), String> {
    let source = concat!(
        "Subject: Greenhouse\r\nContent-Location: https://viewpoint.invalid\r\nSnapshot-Content-Location: https://lookout.invalid\r\n",
        "Content-Type: multipart/related; boundary=m\r\n\r\n",
        "--m\r\nContent-Type: text/html\r\nContent-Location: https://meadow.invalid\r\n\r\n",
        "<p>Maypole</p>\r\n--m\r\nContent-Type: text/css\r\nContent-Location: https://hidden.invalid\r\n\r\nbody {}\r\n--m--\r\n"
    );
    let text = read(Kind::WebArchive, source)?;
    for value in ["Greenhouse", "lookout", "viewpoint", "meadow", "Maypole"] {
        assert!(text.contains(value), "{text}");
    }
    assert!(!text.contains("hidden"));
    Ok(())
}

#[test]
fn handwritten_notebook_annotations_survive_beside_sources() -> Result<(), String> {
    let source = r#"{
        "nbformat":4,
        "metadata":{"authors":[{"name":"Thistle"}],"widgets":{"state":"Hiddenwidget"}},
        "cells":[{"cell_type":"raw","source":"Cornflower",
            "metadata":{"tags":["meadow"],"custom":{"review":"Remember azaleas"},"execution":{"when":"Hiddentime"}}}]
    }"#;
    let text = read(Kind::Notebook, source)?;
    for value in ["Thistle", "Cornflower", "meadow", "Remember azaleas"] {
        assert!(text.contains(value), "{text}");
    }
    assert!(!text.contains("Hidden"));
    Ok(())
}

#[test]
fn an_oversized_extension_cannot_erase_the_rest_of_a_card() -> Result<(), String> {
    let source = format!(
        "BEGIN:VCARD\nFN:Starling\nX-ARCHIVE;LABEL=Boxwood:{}\nNOTE:Data: Brighton, West\nEND:VCARD\n",
        "A".repeat(1 << 20)
    );
    let text = read(Kind::Contact, &source)?;
    for value in ["Starling", "Boxwood", "Brighton"] {
        assert!(text.contains(value), "{value} missing");
    }
    assert!(text.len() < 128);
    Ok(())
}

#[test]
fn source_attribution_in_notes_is_not_a_hidden_cells_input() -> Result<(), String> {
    let source = r#"{
        "nbformat":4,
        "metadata":{"source":"Ravenhill","note":"Data: Brighton, West","logo":"data:image/png;base64,Hiddenimage"},
        "cells":[{"cell_type":"code","source":"Hiddenformula","outputs":[{"text":"Hiddenresult"}],
            "metadata":{"jupyter":{"source_hidden":true},"custom":{"source":"Watermill"}}}]
    }"#;
    let text = read(Kind::Notebook, source)?;
    for value in ["Ravenhill", "Brighton", "Watermill"] {
        assert!(text.contains(value), "{value} missing in {text}");
    }
    assert!(!text.contains("Hidden"), "{text}");
    let cut = extract_stream(
        Cursor::new(source.as_bytes()),
        Kind::Notebook,
        &Limits {
            max_chars: 5,
            ..Limits::default()
        },
        Instant::now() + Duration::from_secs(3),
    )
    .map_err(|e| e.reason)?;
    assert_eq!(cut.outcome, "cut chars");
    assert!(read(Kind::Notebook, r#"{"nbformat":3,"worksheets":[]}"#).is_err());
    Ok(())
}

#[test]
fn older_contacts_decode_fields_before_splitting_names() -> Result<(), String> {
    let source = concat!(
        "BEGIN:VCARD\r\nVERSION:2.1\r\n",
        "FN;CHARSET=\"ISO-8859-1\";ENCODING=quoted-printable:Andr=E9 Marti=\r\nnez\r\n",
        "ORG;CHARSET=ISO-8859-1:Meadowland\r\n",
        "N;ENCODING=QUOTED-PRINTABLE;CHARSET=UTF-8:Garc=C3=\r\n=ADa;Jos=C3=A9;;;\r\n",
        "NOTE;ENCODING=QUOTED-PRINTABLE:Springdale=20address\r\n",
        "PHOTO;ENCODING=b:Hiddenpixels=\r\n",
        "ATTACH;VALUE=BINARY;ENCODING=QUOTED-PRINTABLE:Hiddenbytes\r\n",
        "TEL:12345\r\nEND:VCARD\r\n"
    );
    let doc = extract_stream(
        Cursor::new(source),
        Kind::Contact,
        &Limits::default(),
        Instant::now() + Duration::from_secs(3),
    )
    .map_err(|e| e.reason)?;
    assert_eq!(doc.title.as_deref(), Some("André Martinez"));
    for word in ["García José", "Meadowland", "Springdale address", "12345"] {
        assert!(doc.text.contains(word), "{word} missing from {}", doc.text);
    }
    assert!(!doc.text.contains("Hidden"));
    Ok(())
}

#[test]
fn calendar_soft_breaks_and_windows_characters() -> Result<(), String> {
    let source = concat!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\n",
        "SUMMARY;encoding=\"QUOTED-PRINTABLE\";charset=WINDOWS-1252:Caf=E9 d=92E=\n",
        "t=E9 =80\n",
        "DESCRIPTION;ENCODING=QUOTED-PRINTABLE;CHARSET=cp1251:=CC=EE=F1=EA=E2=E0\n",
        "BEGIN:VALARM\nDESCRIPTION;ENCODING=QUOTED-PRINTABLE:Hidden\nEND:VALARM\n",
        "END:VEVENT\nEND:VCALENDAR\n"
    );
    assert_eq!(read(Kind::Calendar, source)?, "Café d’Eté €\nМосква");
    Ok(())
}

#[test]
fn data_label_without_a_space_is_prose() -> Result<(), String> {
    for comma in [",", "\\,"] {
        let doc = format!(
            "BEGIN:VCALENDAR\nDESCRIPTION:Data:Windermere{comma} May\nATTACH:data:;base64,Hidden\nX-ICON:DATA:image/png{comma}Hidden\nEND:VCALENDAR\n"
        );
        assert_eq!(read(Kind::Calendar, &doc)?, "Data:Windermere, May");
    }
    Ok(())
}

#[test]
fn custom_outputs_and_attachments_are_written_notes() -> Result<(), String> {
    for doc in [
        r#"{"nbformat":4,"metadata":{"survey":{"outputs":"Brookhaven"}},"cells":[{"source":"Plan","metadata":{"attachments":"Goldenrod"},"outputs":[{"text":"Hidden"}],"attachments":{"note":"Hidden"}}]}"#,
        r#"{"nbformat":3,"worksheets":[{"metadata":{"outputs":"Brookhaven","attachments":"Goldenrod"},"cells":[{"input":"Plan","outputs":[{"text":"Hidden"}]}]}]}"#,
    ] {
        let text = read(Kind::Notebook, doc)?;
        assert_eq!(text, "Plan\nBrookhaven\nGoldenrod");
    }
    Ok(())
}

#[test]
fn metadata_numbers_survive_without_execution_counters() -> Result<(), String> {
    let doc = r#"{"nbformat":4,"metadata":{"survey":{"allocation":5267038,"samples":[-450,18.75]}},"cells":[{"source":"Sampling","execution_count":9231}]}"#;
    assert_eq!(read(Kind::Notebook, doc)?, "Sampling\n5267038\n-450\n18.75");
    Ok(())
}

#[test]
fn pasted_pictures_leave_captions_links_and_later_text_in_budget() -> Result<(), String> {
    let doc = format!(
        r#"{{"nbformat":4,"cells":[{{"cell_type":"markdown","source":["Before [![Sunset](DaTa:image/p","ng;base64,{}"," )](https://example.invalid/path) after"]}}],"metadata":{{"note":"Map <data:text/plain,Hidden%20bytes> legend","label":"Data:Windermere, May"}}}}"#,
        "QUJD".repeat(1024)
    );
    let result = extract_stream(
        Cursor::new(doc),
        Kind::Notebook,
        &Limits {
            max_chars: 160,
            ..Limits::default()
        },
        Instant::now() + Duration::from_secs(3),
    )
    .map_err(|e| e.reason)?;
    assert_eq!(result.outcome, "full");
    for word in [
        "Before",
        "Sunset",
        "https://example.invalid/path",
        "after",
        "Map",
        "legend",
        "Windermere",
    ] {
        assert!(
            result.text.contains(word),
            "{word} missing from {}",
            result.text
        );
    }
    assert!(!result.text.contains("QUJD") && !result.text.contains("Hidden"));
    Ok(())
}

#[test]
fn bare_notebook_thumbnail_does_not_consume_a_note() -> Result<(), String> {
    let blob = "rP+83te/g9Ay".repeat(512);
    let doc = format!(
        r#"{{"nbformat":4,"cells":[],"metadata":{{"thumbnail":"{blob}","note":"Orchid {blob} Laburnum"}}}}"#
    );
    let text = read(Kind::Notebook, &doc)?;
    assert!(text.contains("Orchid") && text.contains("Laburnum"));
    assert!(!text.contains("rP+83te"));
    Ok(())
}

#[test]
fn long_words_urls_and_code_survive_notebook_extraction() -> Result<(), String> {
    let token = "rP+83te/g9Ay".repeat(512);
    let code = format!("value = {token}");
    let url = format!("https://example.invalid/{token}");
    let words = "こんにちは".repeat(600);
    let name = "LongVariableName".repeat(384);
    let doc = format!(
        r#"{{"nbformat":4,"cells":[{{"cell_type":"code","source":"{code}"}}],"metadata":{{"link":"{url}","notes":["{words}","{name}"]}}}}"#
    );
    assert_eq!(
        read(Kind::Notebook, &doc)?,
        format!("{code}\n{url}\n{words}\n{name}")
    );
    Ok(())
}

#[test]
fn legacy_charset_without_transfer_encoding_is_local_to_the_field() -> Result<(), String> {
    let source = b"BEGIN:VCARD\nFN;CHARSET=ISO-8859-1:Ren\xe9\nNOTE:Z\xc3\xbcrich\nEND:VCARD\n";
    let doc = extract_stream(
        Cursor::new(source),
        Kind::Contact,
        &Limits::default(),
        Instant::now() + Duration::from_secs(3),
    )
    .map_err(|e| e.reason)?;
    assert_eq!(doc.text, "René\nZürich");
    Ok(())
}

#[test]
fn organizer_folds_headers_and_keeps_component_boundaries() -> Result<(), String> {
    let source = concat!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\n",
        "SUMMARY;ENCODING=\n QUOTED-PRINTABLE;CHARSET=UTF-8:Wil=\nlowbank\n",
        "DESCRIPTION;ENCODING=QUOTED-PRINTABLE:Waterfall=\n",
        "BEGIN:VALARM\nDESCRIPTION:Hidden\nEND:VALARM\n",
        "LOCATION:Orchard\nEND:VEVENT\nEND:VCALENDAR\n"
    );
    let text = read(Kind::Calendar, source)?;
    assert!(text.contains("Willowbank") && text.contains("Waterfall") && text.contains("Orchard"));
    assert!(!text.contains("Hidden"));
    Ok(())
}

#[test]
fn undeclared_non_utf8_contact_data_is_still_rejected() {
    assert!(
        extract_stream(
            Cursor::new(b"BEGIN:VCARD\nFN:Ren\xe9\nEND:VCARD\n"),
            Kind::Contact,
            &Limits::default(),
            Instant::now() + Duration::from_secs(3),
        )
        .is_err()
    );
}
