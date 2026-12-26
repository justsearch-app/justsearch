//! The older character sets of web pages belong to a page that is a file of its own, so that an
//! update reads no archive and no mail again.
use jsr_extract::{Kind, Limits, extract};

#[test]
fn only_a_page_of_its_own_knows_the_older_character_sets_and_says_so_in_its_name()
-> Result<(), Box<dyn std::error::Error>> {
    let page = b"<html><head><meta charset=\"iso-8859-2\"></head><body><p>g\xea\xb6l\xb1</p></body></html>";
    let dir = std::env::temp_dir().join(format!("jsr-web-charsets-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let alone = dir.join("page.html");
    std::fs::write(&alone, page)?;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("page.html", zip::write::SimpleFileOptions::default())?;
    std::io::Write::write_all(&mut zip, page)?;
    let packed = dir.join("page.zip");
    std::fs::write(&packed, zip.finish()?.into_inner())?;
    let top = extract(&alone, &Limits::default()).map_err(|e| e.reason);
    let inside = extract(&packed, &Limits::default()).map_err(|e| e.reason);
    std::fs::remove_dir_all(&dir)?;
    assert_eq!(top?.text, "gęślą");
    assert!(!inside?.text.contains("gęślą"));
    assert_eq!(Kind::Html.maker(), "html 2-c1");
    assert_eq!(Kind::Html.embedded(), "html 2");
    Ok(())
}
