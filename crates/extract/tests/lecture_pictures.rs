//! Neutral authoring examples: a dark photograph on a white slide. No office application,
//! OCR installation or outside corpus is necessary to exercise the page geometry.
use std::{
    io::{Cursor, Write},
    time::{Duration, Instant},
};
type Test = Result<(), Box<dyn std::error::Error>>;
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
fn deck(case: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut png = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png, 8, 8);
        e.set_color(if case == "transparent" {
            png::ColorType::Rgba
        } else {
            png::ColorType::Grayscale
        });
        e.set_depth(png::BitDepth::Eight);
        e.write_header()?
            .write_image_data(&vec![0; if case == "transparent" { 256 } else { 64 }])?;
    }
    let rel = |kind: &str, target: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel" Type="{R}/{kind}" Target="{target}"/></Relationships>"#
        )
    };
    let shown = if case == "hidden-slide" { "0" } else { "1" };
    let hidden = if case == "hidden-object" { "1" } else { "0" };
    let source = if case == "linked" {
        "r:link"
    } else {
        "r:embed"
    };
    let after = if case == "covered" { "<p:sp/>" } else { "" };
    let crop = if case == "cropped" {
        "<a:srcRect t=\"50000\"/>"
    } else {
        ""
    };
    let rot = if case == "rotated" {
        "rot=\"5400000\""
    } else {
        ""
    };
    let o = if case == "off-slide" {
        "2500000"
    } else {
        "457200"
    };
    let ext = if case == "not-a-rectangle" {
        "ellipse"
    } else {
        "rect"
    };
    let pic = format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr name="Printed illustration" id="3" hidden="{hidden}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip {source}="rel"/>{crop}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm {rot}><a:off x="{o}" y="228600"/><a:ext cx="914400" cy="457200"/></a:xfrm><a:prstGeom prst="{ext}"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#
    );
    let p = if case == "deleted" { "" } else { &pic };
    let slide = format!(
        r#"<p:sld xmlns:p="{P}" xmlns:a="{A}" xmlns:r="{R}" show="{shown}"><p:cSld><p:spTree>{p}{after}</p:spTree></p:cSld></p:sld>"#
    );
    let present = format!(
        r#"<p:presentation xmlns:p="{P}" xmlns:r="{R}"><p:sldIdLst><p:sldId id="256" r:id="rel"/></p:sldIdLst><p:sldSz cx="1828800" cy="914400"/></p:presentation>"#
    );
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slides/slide4.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/></Types>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [
        ("[Content_Types].xml", types.as_bytes().to_vec()),
        (
            "_rels/.rels",
            rel("officeDocument", "ppt/presentation.xml").into_bytes(),
        ),
        ("ppt/presentation.xml", present.into_bytes()),
        (
            "ppt/_rels/presentation.xml.rels",
            rel("slide", "slides/slide4.xml").into_bytes(),
        ),
        ("ppt/slides/slide4.xml", slide.into_bytes()),
        (
            "ppt/slides/_rels/slide4.xml.rels",
            rel("image", "../media/print.png").into_bytes(),
        ),
        ("ppt/media/print.png", png),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(&data)?;
    }
    Ok(zip.finish()?.into_inner())
}
#[test]
fn the_only_visible_picture_is_placed_in_the_original_slide_frame() -> Test {
    let bytes = deck("shown")?;
    let pages = jsr_office::slide_picture::read(Cursor::new(&bytes), 1, &Default::default())?
        .ok_or("missing selected photo")?;
    assert_eq!(pages.origin, (457200, 228600));
    assert_eq!(pages.extent, (914400, 457200));
    let page = jsr_extract::slide_image::page(
        &bytes,
        1,
        100_000,
        Instant::now() + Duration::from_secs(3),
    )?;
    assert_eq!((page.width, page.height), (288, 144));
    let on = |x: usize, y: usize| page.gray[288 * y + x];
    assert_eq!(
        [
            on(71, 36),
            on(72, 36),
            on(215, 107),
            on(216, 107),
            on(80, 35),
            on(80, 108)
        ],
        [255, 0, 0, 255, 255, 255]
    );
    assert!(matches!(
        jsr_extract::slide_image::page(&bytes, 1, 400, Instant::now() + Duration::from_secs(3)),
        Err(jsr_pictures::Error::OverPixels)
    ));
    assert!(
        jsr_office::slide_picture::read(Cursor::new(&bytes), 2, &Default::default())?.is_none()
    );
    Ok(())
}
#[test]
fn information_not_known_to_be_visible_never_reaches_recognition() -> Test {
    for kind in [
        "hidden-slide",
        "hidden-object",
        "covered",
        "cropped",
        "linked",
        "off-slide",
        "deleted",
        "rotated",
        "not-a-rectangle",
    ] {
        let source = deck(kind)?;
        assert!(
            jsr_office::slide_picture::read(Cursor::new(source), 1, &Default::default())?.is_none(),
            "{kind}"
        );
    }
    let transparent = deck("transparent")?;
    assert!(
        jsr_extract::slide_image::page(
            &transparent,
            1,
            100_000,
            Instant::now() + Duration::from_secs(3)
        )
        .is_err()
    );
    Ok(())
}
