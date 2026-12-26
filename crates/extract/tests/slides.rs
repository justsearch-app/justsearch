//! Slide decks through the real reading: an embedded object's text is part of its ODP, and a
//! deck without words says so.
use jsr_extract::{Limits, extract};
use std::io::Write;

#[test]
fn an_odp_keeps_the_text_of_an_embedded_object() -> Result<(), Box<dyn std::error::Error>> {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;
    let content = format!(
        r#"<office:document-content {ns} office:version="1.3"><office:body><office:presentation><draw:page draw:name="One" draw:master-page-name="M"><draw:frame svg:x="1in" svg:y="1in" svg:width="4in" svg:height="2in"><draw:text-box><text:p>Before object</text:p><text:p><draw:frame><draw:object xlink:href="./Object 1"/></draw:frame>After object</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document-content>"#
    );
    let styles = format!(
        r#"<office:document-styles {ns} office:version="1.3"><office:automatic-styles><style:page-layout style:name="L"><style:page-layout-properties fo:page-width="10in" fo:page-height="5in"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="L"/></office:master-styles></office:document-styles>"#
    );
    let object = format!(
        r#"<office:document-content {ns} office:version="1.3"><office:body><office:text><text:p>Embedded words</text:p></office:text></office:body></office:document-content>"#
    );
    let path = std::env::temp_dir().join(format!("jsr-slides-{}.odp", std::process::id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
    for (name, text) in [
        (
            "mimetype",
            "application/vnd.oasis.opendocument.presentation",
        ),
        ("content.xml", content.as_str()),
        ("styles.xml", styles.as_str()),
        ("Object 1/content.xml", object.as_str()),
        (
            "META-INF/manifest.xml",
            r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.presentation"/><manifest:file-entry manifest:full-path="Object 1/" manifest:media-type="application/vnd.oasis.opendocument.text"/></manifest:manifest>"#,
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    zip.finish()?;
    let got = extract(&path, &Limits::default()).map_err(|e| e.reason);
    std::fs::remove_file(&path)?;
    let got = got?;
    for words in ["Before object", "Embedded words", "After object"] {
        assert!(got.text.contains(words), "{:?}", got.text);
    }
    Ok(())
}

#[test]
fn a_deck_without_words_says_so() -> Result<(), Box<dyn std::error::Error>> {
    let p = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let slide = format!(r#"<p:sld {p}><p:cSld><p:spTree/></p:cSld></p:sld>"#);
    let path = std::env::temp_dir().join(format!("jsr-wordless-{}.pptx", std::process::id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
    for (name, text) in [
        (
            "ppt/presentation.xml",
            format!(
                r#"<p:presentation {p}><p:sldIdLst><p:sldId id="256" r:id="s1"/><p:sldId id="257" r:id="s2"/></p:sldIdLst><p:sldSz cx="9144000" cy="5143500"/></p:presentation>"#
            ),
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships><Relationship Id="s1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="s2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/></Relationships>"#.to_owned(),
        ),
        ("ppt/slides/slide1.xml", slide.clone()),
        ("ppt/slides/slide2.xml", slide),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    zip.finish()?;
    let got = extract(&path, &Limits::default()).map_err(|e| e.reason);
    std::fs::remove_file(&path)?;
    let got = got?;
    assert_eq!(got.outcome, "no-text");
    Ok(())
}

#[test]
fn a_property_title_alone_cannot_make_a_wordless_deck_full()
-> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("jsr-title-only-{}.pptx", std::process::id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path)?);
    for (name, xml) in [
        (
            "ppt/presentation.xml",
            r#"<presentation xmlns="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#,
        ),
        (
            "docProps/core.xml",
            r#"<coreProperties><title>Quarterly report</title></coreProperties>"#,
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(xml.as_bytes())?;
    }
    zip.finish()?;
    let result = extract(&path, &Limits::default()).map_err(|e| e.reason);
    std::fs::remove_file(path)?;
    let got = result?;
    assert_eq!(got.title.as_deref(), Some("Quarterly report"));
    assert_eq!(got.outcome, "no-text");
    assert!(got.text.is_empty());
    Ok(())
}
