//! Mail in the ISO and KOI8 character sets beyond Latin-1 reads as its writer wrote it, in a
//! top-level mail or mailbox; a mail inside an archive reads as before (`mail 10`).
use jsr_extract::{Limits, extract};

fn mail() -> Vec<u8> {
    b"From: Ewa <ewa@example.org>\r\nSubject: =?iso-8859-2?Q?Spotkanie_w_=A3odzi?=\r\n\
        MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
        --b\r\nContent-Type: text/plain; charset=iso-8859-15\r\n\r\nPreis: 20 \xa4 pro Person\r\n\
        --b\r\nContent-Type: text/plain; charset=koi8-r\r\n\r\n\xf0\xd2\xc9\xd7\xc5\xd4\r\n--b--\r\n"
        .to_vec()
}

#[test]
fn a_top_level_mail_reads_iso_and_koi8_character_sets() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("jsr-mail-charsets-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("note.eml", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, &mail())?;
    let zipped = zip.finish()?.into_inner();
    let mut mbox = b"From ewa@example.org Fri Mar  4 09:12:00 2016\n".to_vec();
    mbox.extend(mail().iter().filter(|&&b| b != b'\r'));
    let read =
        |name: &str, bytes: &[u8]| -> Result<jsr_extract::Extracted, Box<dyn std::error::Error>> {
            let path = dir.join(name);
            std::fs::write(&path, bytes)?;
            Ok(extract(&path, &Limits::default()).map_err(|e| e.reason)?)
        };
    let top = read("note.eml", &mail())?;
    let boxed = read("notes.mbox", &mbox)?;
    let inside = read("notes.zip", &zipped)?;
    std::fs::remove_dir_all(&dir)?;
    for (name, e) in [("eml", &top), ("mbox", &boxed)] {
        assert!(e.text.contains("Spotkanie w Łodzi"), "{name}: {:?}", e.text);
        assert!(
            e.text.contains("Preis: 20 € pro Person"),
            "{name}: {:?}",
            e.text
        );
        assert!(e.text.contains("Привет"), "{name}: {:?}", e.text);
        assert!(
            !e.warnings.iter().any(|w| w.contains("charset")),
            "{name}: {:?}",
            e.warnings
        );
    }
    assert!(
        inside.text.contains("Preis: 20 ¤ pro Person"),
        "{:?}",
        inside.text
    );
    assert!(!inside.text.contains("Привет"), "{:?}", inside.text);
    Ok(())
}
