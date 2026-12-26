use std::{
    io::Write,
    process::{Command, Stdio},
};
fn helper(bytes: &[u8], bound: &str) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_jsr"))
        .args(["helper", "draw", "picture", bound])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child.stdin.take().ok_or("no stdin")?.write_all(bytes)?;
    Ok(child.wait_with_output()?)
}
/// A folder that goes with its test.
struct Folder(std::path::PathBuf);
impl Folder {
    fn new(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("jsr-drawing-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// The program as the helper of a reader, by its full path: Windows confines no other. A test built
/// on Linux knows its path without the drive.
fn helper_command() -> std::io::Result<Vec<std::ffi::OsString>> {
    let program = std::path::absolute(env!("CARGO_BIN_EXE_jsr"))?;
    Ok(vec![program.into(), "helper".into()])
}
#[test]
fn drawing_helper_refuses_oversized_input_and_waits_for_confirmation()
-> Result<(), Box<dyn std::error::Error>> {
    let mut wire = 2u64.to_le_bytes().to_vec();
    wire.extend([0, 0, 0]);
    let out = helper(&wire, "file-bytes=1")?;
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let picture = include_bytes!("../../pictures/tests/data/color.png");
    wire = (picture.len() as u64).to_le_bytes().to_vec();
    wire.extend(picture);
    wire.push(0);
    wire.extend(1u64.to_le_bytes());
    let out = helper(&wire, "file-bytes=10000")?;
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    Ok(())
}
#[test]
fn drawing_fingerprints_the_sent_snapshot() -> Result<(), Box<dyn std::error::Error>> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pictures/tests/data/color.png");
    let cmd = helper_command()?;
    let mut drawing = jsr_scans::drawing::Drawing::open(
        std::fs::File::open(path)?,
        [0; 32],
        "picture",
        &cmd,
        jsr_engine::Bounds::default().scans(),
        50_000_000,
    )?
    .map_err(|_| "input refused")?;
    assert_eq!(
        drawing.start(|_| {})?,
        Err(jsr_scans::drawing::Refused::Changed)
    );
    Ok(())
}

/// The reader of a whole PDF, through the real confined helper.
#[test]
fn a_whole_pdf_is_asked_page_by_page_and_a_refused_page_spoils_no_other()
-> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, ASK_WORDS, Drawing, Viewed};
    use sha2::Digest;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../render/tests/data/colors.pdf");
    let cmd = helper_command()?;
    let mut view = Drawing::open(
        std::fs::File::open(&path)?,
        sha2::Sha256::digest(std::fs::read(&path)?).into(),
        "pdf",
        &cmd,
        jsr_engine::Bounds::default().scans(),
        1_000_000,
    )?
    .map_err(|_| "input refused")?
    .with_whole_view();
    assert_eq!(view.start(|_| {})?, Ok(()));
    let Viewed::Answer { notes, rgb, .. } = view.view(ASK_SIZES, 0, 0)? else {
        return Err("no sizes".into());
    };
    let sizes: serde_json::Value = serde_json::from_str(&notes)?;
    assert!(rgb.is_empty() && sizes["pages"] == 1, "{notes}");
    let (w, h) = (sizes["sizes"][0][0].as_f64(), sizes["sizes"][0][1].as_f64());
    let shape = h.ok_or("height")? / w.ok_or("width")?;
    assert!(matches!(
        view.view(ASK_DRAW, 1, 60_000)?,
        Viewed::OverPixels
    ));
    assert!(matches!(view.view(ASK_DRAW, 2, 300)?, Viewed::Failed(_)));
    assert!(matches!(view.view(9, 1, 300)?, Viewed::Failed(_)));
    let Viewed::Answer {
        width, height, rgb, ..
    } = view.view(ASK_DRAW, 1, 300)?
    else {
        return Err("the page did not come after a refused one".into());
    };
    assert_eq!(width, 300);
    assert!((f64::from(height) - 300.0 * shape).abs() <= 1.0);
    assert_eq!(rgb.len(), 300 * height as usize * 3);
    assert!(matches!(view.view(ASK_WORDS, 1, 0)?, Viewed::Answer { .. }));
    Ok(())
}

/// A PDF in a mail through the same helper: its pages and words as if it were the file, also from
/// a helper that begins with a page. A file without parts has none.
#[test]
fn a_pdf_in_a_mail_is_shown_like_a_file_of_its_own() -> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, Drawing, Viewed};
    use sha2::Digest;
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../render/tests/data");
    let own = std::fs::read(data.join("colors.pdf"))?;
    let head = b"Subject: Bill\nContent-Type: multipart/mixed; boundary=b\n\n--b\n\nLook\n--b\n\
        Content-Type: application/pdf; name=bill.pdf\nContent-Transfer-Encoding: binary\n\n";
    let mail = [head.as_slice(), &own, b"\n--b--\n"].concat();
    let folder = std::env::temp_dir().join(format!("jsr-mail-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("bill.eml"), &mail)?;
    let open = |kind: &str, number| -> Result<Drawing, Box<dyn std::error::Error>> {
        let view = Drawing::open(
            std::fs::File::open(folder.join("bill.eml"))?,
            sha2::Sha256::digest(&mail).into(),
            kind,
            &helper_command()?,
            jsr_engine::Bounds::default().scans(),
            1_000_000,
        )?
        .map_err(|_| "input refused")?;
        Ok(view.with_whole_view().with_book(0, number))
    };
    let mut whole = open("mail", 1)?;
    assert_eq!(whole.start(|_| {})?, Ok(()));
    let Viewed::Answer { notes, .. } = whole.view(ASK_SIZES, 0, 0)? else {
        return Err("no sizes".into());
    };
    let sizes: serde_json::Value = serde_json::from_str(&notes)?;
    assert_eq!(
        sizes["pages"],
        jsr_render::Book::open(&own).map_err(|_| "book")?.pages()
    );
    let mut again = open("mail", 1)?;
    assert_eq!(again.start(|_| {})?, Ok(()));
    assert!(matches!(
        again.view(ASK_DRAW, 1, 300)?,
        Viewed::Answer { width: 300, .. }
    ));
    let mut none = open("mail", 2)?;
    assert_eq!(none.start(|_| {})?, Ok(()));
    assert!(matches!(none.view(ASK_SIZES, 0, 0)?, Viewed::Failed(_)));
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

/// Pictures through the same helper: upright, in their own size, and drawn as small as asked.
#[test]
fn a_picture_is_shown_upright_and_every_page_of_a_scan_has_its_size()
-> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, Drawing, Viewed};
    use sha2::Digest;
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pictures/tests/data");
    for name in [
        "turned.jpeg",
        "turned-postcard.webp",
        "color.png",
        "pages.tiff",
    ] {
        let bytes = std::fs::read(folder.join(name))?;
        let cmd = helper_command()?;
        let mut view = Drawing::open(
            std::fs::File::open(folder.join(name))?,
            sha2::Sha256::digest(&bytes).into(),
            "picture",
            &cmd,
            jsr_engine::Bounds::default().scans(),
            1_000_000,
        )?
        .map_err(|_| "input refused")?
        .with_whole_view();
        assert_eq!(view.start(|_| {})?, Ok(()));
        let Viewed::Answer { notes, .. } = view.view(ASK_SIZES, 0, 0)? else {
            return Err("no sizes".into());
        };
        let told: serde_json::Value = serde_json::from_str(&notes)?;
        let sizes: Vec<(u32, u32)> = serde_json::from_value(told["sizes"].clone())?;
        assert_eq!(told["pages"], jsr_pictures::page_count(&bytes)?, "{name}");
        for (n, (w, h)) in sizes.iter().enumerate() {
            let Viewed::Answer {
                width, height, rgb, ..
            } = view.view(ASK_DRAW, n as u32 + 1, *w)?
            else {
                return Err(format!("{name} has no page {}", n + 1).into());
            };
            assert_eq!((width, height), (*w, *h), "{name}, page {}", n + 1);
            assert_eq!(rgb.len(), (w * h * 3) as usize);
        }
        let (w, h) = sizes[0];
        let Viewed::Answer { width, height, .. } = view.view(ASK_DRAW, 1, w.div_ceil(4))? else {
            return Err("no small one".into());
        };
        assert!(width >= w.div_ceil(4) && width < w && height < h, "{name}");
        let beyond = sizes.len() as u32 + 1;
        assert!(matches!(
            view.view(ASK_DRAW, beyond, 100)?,
            Viewed::Failed(_)
        ));
        assert!(matches!(
            view.view(ASK_DRAW, 1, 100)?,
            Viewed::Answer { .. }
        ));
    }
    Ok(())
}

/// An iPhone photo opened whole comes in its colours; one that cannot be read says so, which is
/// no fault of the window. A system without a program for such photos is told apart.
#[cfg(target_os = "linux")]
#[test]
fn an_iphone_photo_is_shown_whole_in_its_colours_and_a_broken_one_is_told()
-> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, Drawing, Refused, Viewed};
    use sha2::Digest;
    let photo = include_bytes!("../../scans/src/photo-probe.heic");
    let folder = std::env::temp_dir().join(format!("jsr-photo-view-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    for (name, bytes) in [("whole.heic", &photo[..]), ("cut.heic", &photo[..300])] {
        std::fs::write(folder.join(name), bytes)?;
        let mut view = Drawing::open(
            std::fs::File::open(folder.join(name))?,
            sha2::Sha256::digest(bytes).into(),
            "picture",
            &helper_command()?,
            jsr_engine::Bounds::default().scans(),
            1_000_000,
        )?
        .map_err(|_| "input refused")?
        .with_whole_view();
        if !jsr_scans::photo::available() {
            assert!(matches!(view.start(|_| {})?, Err(Refused::NoReader(_))));
            continue;
        }
        assert_eq!(view.start(|_| {})?, Ok(()));
        let sizes = view.view(ASK_SIZES, 0, 0)?;
        if name == "cut.heic" {
            assert!(matches!(sizes, Viewed::Failed(why) if why.contains("HEIC")));
            continue;
        }
        assert!(matches!(sizes, Viewed::Answer { notes, .. } if notes.contains("[[64,64]]")));
        let Viewed::Answer { rgb, .. } = view.view(ASK_DRAW, 1, 64)? else {
            return Err("no picture".into());
        };
        // Red beside blue; in grey every channel would be the same.
        assert!(rgb[6] > 150 && rgb[8] < 100, "{:?}", &rgb[..12]);
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

/// A web page, a note, a plain text and code, through the same confined helper.
#[test]
fn a_text_comes_in_pieces_and_nothing_of_it_but_words() -> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_FORM, ASK_SIZES, Drawing, Viewed};
    use sha2::Digest;
    let folder = Folder::new("texts")?;
    let open = |name: &str, kind: &str, bytes: &[u8]| -> Result<_, Box<dyn std::error::Error>> {
        let path = folder.0.join(name);
        std::fs::write(&path, bytes)?;
        let cmd = helper_command()?;
        let mut view = Drawing::open(
            std::fs::File::open(&path)?,
            sha2::Sha256::digest(bytes).into(),
            kind,
            &cmd,
            jsr_engine::Bounds::default().scans(),
            1_000_000,
        )?
        .map_err(|_| "input refused")?
        .with_whole_view();
        assert_eq!(view.start(|_| {})?, Ok(()));
        Ok(view)
    };
    let told =
        |view: &mut Drawing, ask, n| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
            match view.view(ask, n, 0)? {
                Viewed::Answer { notes, rgb, .. } if rgb.is_empty() => {
                    Ok(serde_json::from_str(&notes)?)
                }
                _ => Err("no answer".into()),
            }
        };
    let mut page = open(
        "a.html",
        "web",
        b"<h1 onclick=a()>Titel</h1><script>a()</script><p><a href='javascript:a()'>Mehr</a>",
    )?;
    assert_eq!(
        told(&mut page, ASK_SIZES, 0)?,
        serde_json::json!({"pieces": 1, "cut": false})
    );
    assert_eq!(
        told(&mut page, ASK_FORM, 1)?,
        serde_json::json!([
            ["h", 1, 0, 0, [["Titel", 0]]],
            ["p", null, 0, 0, [["Mehr", 8]]]
        ])
    );
    assert!(matches!(page.view(ASK_FORM, 2, 0)?, Viewed::Failed(_)));
    assert!(matches!(page.view(ASK_DRAW, 1, 300)?, Viewed::Failed(_)));
    assert!(
        told(&mut page, ASK_FORM, 1).is_ok(),
        "a refused question ends nothing"
    );

    let letter = include_bytes!("../../extract/tests/data/embed-ole-book.docx");
    let mut word = open("a.docx", "word", letter)?;
    assert!(
        told(&mut word, ASK_FORM, 1)?
            .as_array()
            .is_some_and(|b| !b.is_empty())
    );
    let mut broken = open("b.docx", "word", &letter[..letter.len() / 2])?;
    assert!(matches!(broken.view(ASK_SIZES, 0, 0)?, Viewed::Failed(_)));

    // Files of an archive: code keeps its indentation, a note looks like one.
    let inside: jsr_scans::drawing::Gathered = [
        ("name", "a.py", ""),
        ("code", "def f():\n    return 1\n", ""),
        ("name", "b.md", ""),
        ("note", "Ein **Wort**\n", ""),
        ("table", "Tag\tm\n1\t2\n", ""),
        ("zip", "c.bin\n", "0 heading 1\n"),
    ]
    .map(|(kind, text, marks)| (kind.into(), text.into(), marks.into(), Vec::new()))
    .into();
    let command = helper_command()?;
    let mut zip = Drawing::gathered(
        serde_json::to_vec(&inside)?,
        &command,
        jsr_engine::Bounds::default().scans(),
    )?;
    assert_eq!(zip.start(|_| {})?, Ok(()));
    assert_eq!(
        told(&mut zip, ASK_FORM, 1)?,
        serde_json::json!([
            ["h", 1, 0, 0, [["a.py", 0]]],
            ["code", null, 0, 0, [["def f():\n    return 1", 0]]],
            ["h", 1, 0, 0, [["b.md", 0]]],
            ["p", null, 0, 0, [["Ein ", 0], ["Wort", 1]]],
            ["table", {"head":true,"rows":[[[["Tag",0]],[["m",0]]],[[["1",0]],[["2",0]]]],"wide":[]}, 0, 0, []],
            ["h", 1, 0, 0, [["c.bin", 0]]]
        ])
    );
    // An event is laid out; a calendar without one is not, and its saved text stands instead.
    let event = b"BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Fair\nDTSTART:20250418T180000\nEND:VEVENT\nEND:VCALENDAR\n";
    let mut calendar = open("a.ics", "calendar", event)?;
    assert_eq!(
        told(&mut calendar, ASK_FORM, 1)?,
        serde_json::json!([
            ["h", 2, 0, 0, [["Fair", 0]]],
            ["p", null, 0, 0, [["18 April 2025, 18:00", 0]]]
        ])
    );
    for (name, kind) in [
        ("b.ics", "calendar"),
        ("b.vcf", "contact"),
        ("b.ipynb", "notebook"),
    ] {
        let mut none = open(name, kind, b"BEGIN:VCALENDAR\nEND:VCALENDAR\n")?;
        assert!(matches!(none.view(ASK_SIZES, 0, 0)?, Viewed::Failed(_)));
    }
    let mut broken = open("b.zip", jsr_scans::drawing::GATHERED, b"[1]")?;
    assert!(matches!(broken.view(ASK_SIZES, 0, 0)?, Viewed::Failed(_)));

    let text: String = (0..20_000).map(|n| format!("Zeile {n}\n")).collect();
    let mut long = open("a.log", "plain", text.as_bytes())?;
    let pieces = told(&mut long, ASK_SIZES, 0)?["pieces"]
        .as_u64()
        .ok_or("pieces")?;
    assert!(pieces > 1);
    let mut back = String::new();
    for n in 1..=pieces {
        for block in told(&mut long, ASK_FORM, n as u32)?
            .as_array()
            .ok_or("blocks")?
        {
            assert_eq!(block[0], "plain");
            back += block[4][0][0].as_str().ok_or("text")?;
            back.push('\n');
        }
    }
    assert!(back == text, "every line once and in order");
    Ok(())
}

/// Slides through the same helper: their sizes, one as a description, and a picture on it.
#[test]
fn a_presentation_is_described_slide_by_slide_and_gives_its_pictures()
-> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_PICTURE, ASK_SIZES, Drawing, SLIDES, Viewed};
    use sha2::Digest;
    let ns = r#"xmlns:p="p" xmlns:a="a" xmlns:r="r""#;
    let picture = include_bytes!("../../pictures/tests/data/color.png");
    let parts: [(&str, Vec<u8>); 5] = [
        ("ppt/presentation.xml", format!(r#"<p:presentation {ns}><p:sldIdLst><p:sldId r:id="s"/></p:sldIdLst></p:presentation>"#).into()),
        ("ppt/_rels/presentation.xml.rels", br#"<Relationships><Relationship Id="s" Type="x/slide" Target="slides/a.xml"/></Relationships>"#.to_vec()),
        ("ppt/slides/a.xml", format!(r#"<p:sld {ns}><p:cSld><p:spTree><p:pic><p:blipFill><a:blip r:embed="i"/></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="127000" cy="127000"/></a:xfrm></p:spPr></p:pic></p:spTree></p:cSld></p:sld>"#).into()),
        ("ppt/slides/_rels/a.xml.rels", br#"<Relationships><Relationship Id="i" Type="x/image" Target="../media/a.png"/></Relationships>"#.to_vec()),
        ("ppt/media/a.png", picture.to_vec()),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in &parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(bytes)?;
    }
    let bytes = zip.finish()?.into_inner();
    let folder = Folder::new("pptx")?;
    let path = folder.0.join("described.pptx");
    std::fs::write(&path, &bytes)?;
    let cmd = helper_command()?;
    let mut view = Drawing::open(
        std::fs::File::open(&path)?,
        sha2::Sha256::digest(&bytes).into(),
        SLIDES,
        &cmd,
        jsr_engine::Bounds::default().scans(),
        1_000_000,
    )?
    .map_err(|_| "input refused")?
    .with_whole_view();
    assert_eq!(view.start(|_| {})?, Ok(()));
    let mut told = |ask, page, width| -> Result<_, Box<dyn std::error::Error>> {
        match view.view(ask, page, width)? {
            Viewed::Answer { notes, rgb, .. } => Ok((
                serde_json::from_str::<serde_json::Value>(&notes)?,
                rgb.len(),
            )),
            _ => Err("no answer".into()),
        }
    };
    let (sizes, _) = told(ASK_SIZES, 0, 0)?;
    assert_eq!(
        sizes,
        serde_json::json!({"pages": 1, "sizes": [[720.0, 540.0]]})
    );
    let (slide, none) = told(ASK_DRAW, 1, 600)?;
    assert_eq!(
        (&slide["items"][0]["fill"]["picture"], none),
        (&serde_json::json!(0), 0)
    );
    let (about, points) = told(ASK_PICTURE, 0, 5000)?;
    let of = |k: usize| about["size"][k].as_u64().unwrap_or(0) as usize;
    assert!(points >= of(0) * of(1) * 3 && points > 0, "{about}");
    assert!(told(ASK_PICTURE, 7, 5000).is_err());
    assert!(
        told(ASK_DRAW, 1, 600).is_ok(),
        "a missing picture spoils nothing"
    );
    Ok(())
}

/// A Word file through the same helper: its look, its text in pieces, and a picture in it.
#[test]
fn a_word_file_is_described_piece_by_piece_and_gives_its_pictures()
-> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_DRAW, ASK_PICTURE, ASK_SIZES, ASK_WORDS, Drawing, PAPER, Viewed};
    use sha2::Digest;
    let picture = include_bytes!("../../pictures/tests/data/color.png");
    let shown = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="127000" cy="127000"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="i"/></pic:blipFill><pic:spPr/></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let words = "<w:p><w:r><w:t>Tide</w:t></w:r></w:p>".repeat(500);
    let parts: [(&str, Vec<u8>); 3] = [
        ("word/document.xml", format!(r#"<w:document xmlns:w="w" xmlns:a="a" xmlns:wp="wp" xmlns:pic="pic" xmlns:r="r"><w:body>{shown}{words}</w:body></w:document>"#).into()),
        ("word/_rels/document.xml.rels", br#"<Relationships><Relationship Id="i" Type="x/image" Target="media/a.png"/></Relationships>"#.to_vec()),
        ("word/media/a.png", picture.to_vec()),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let plain =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in &parts {
        zip.start_file(*name, plain)?;
        zip.write_all(bytes)?;
    }
    let bytes = zip.finish()?.into_inner();
    let folder = Folder::new("docx")?;
    let path = folder.0.join("described.docx");
    std::fs::write(&path, &bytes)?;
    let cmd = helper_command()?;
    let mut view = Drawing::open(
        std::fs::File::open(&path)?,
        sha2::Sha256::digest(&bytes).into(),
        PAPER,
        &cmd,
        jsr_engine::Bounds::default().scans(),
        1_000_000,
    )?
    .map_err(|_| "input refused")?
    .with_whole_view();
    assert_eq!(view.start(|_| {})?, Ok(()));
    let mut told = |ask, page, width| -> Result<_, Box<dyn std::error::Error>> {
        match view.view(ask, page, width)? {
            Viewed::Answer { notes, rgb, .. } => Ok((
                serde_json::from_str::<serde_json::Value>(&notes)?,
                rgb.len(),
            )),
            _ => Err("no answer".into()),
        }
    };
    let (head, _) = told(ASK_SIZES, 0, 0)?;
    assert_eq!(head["pieces"], serde_json::json!(2));
    let (first, none) = told(ASK_DRAW, 1, 600)?;
    let thing = &first["blocks"][0]["r"][0]["thing"];
    assert_eq!(
        (&thing["items"][0]["fill"]["picture"], none),
        (&serde_json::json!(0), 0)
    );
    let (last, _) = told(ASK_DRAW, 2, 600)?;
    assert_eq!(last["blocks"].as_array().map(Vec::len), Some(102));
    let (about, points) = told(ASK_PICTURE, 0, 5000)?;
    let of = |k: usize| about["size"][k].as_u64().unwrap_or(0) as usize;
    assert!(points >= of(0) * of(1) * 3 && points > 0, "{about}");
    for (ask, page) in [
        (ASK_DRAW, 0),
        (ASK_DRAW, 3),
        (ASK_PICTURE, 7),
        (ASK_WORDS, 1),
    ] {
        assert!(told(ask, page, 600).is_err(), "{ask} {page}");
    }
    assert!(told(ASK_DRAW, 1, 600).is_ok(), "a refusal spoils nothing");
    Ok(())
}

/// A list of values: how it lies is said with its beginning, and of a long one the part around the
/// asked line comes.
#[test]
fn a_long_list_is_handed_over_around_the_asked_line() -> Result<(), Box<dyn std::error::Error>> {
    use jsr_scans::drawing::{ASK_FORM, ASK_SIZES, Drawing, LIST, Viewed};
    use sha2::Digest;
    let bytes = "a,b,c,d,e,f,g,h\n".repeat(150_000).into_bytes();
    let folder = Folder::new("csv")?;
    let path = folder.0.join("long.csv");
    std::fs::write(&path, &bytes)?;
    let cmd = helper_command()?;
    let mut view = Drawing::open(
        std::fs::File::open(&path)?,
        sha2::Sha256::digest(&bytes).into(),
        LIST,
        &cmd,
        jsr_engine::Bounds::default().scans(),
        1_000_000,
    )?
    .map_err(|_| "input refused")?
    .with_whole_view();
    assert_eq!(view.start(|_| {})?, Ok(()));
    let mut told = |ask, n| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        match view.view(ask, n, 0)? {
            Viewed::Answer { notes, .. } => Ok(serde_json::from_str(&notes)?),
            other => Err(format!("{other:?}").into()),
        }
    };
    let about = told(ASK_SIZES, 140_000)?;
    let last = u32::try_from(about["pieces"].as_u64().ok_or("pieces")?)?;
    let gap = &about["sheets"][0]["gap"];
    assert!(gap[1].as_u64().is_some_and(|n| n < 140_000), "{gap}");
    let rows = told(ASK_FORM, last)?;
    let end = rows.as_array().and_then(|r| r.last()).ok_or("rows")?;
    assert!(end[1].as_u64().is_some_and(|n| n > 140_000), "{end}");
    Ok(())
}

/// A workbook through the same helper: what it is made of, and its cells once in parts.
#[test]
fn a_workbook_is_described_and_hands_over_each_part_once() -> Result<(), Box<dyn std::error::Error>>
{
    use jsr_scans::drawing::{
        ASK_DRAW, ASK_FORM, ASK_PICTURE, ASK_SIZES, ASK_WORDS, Drawing, SHEETS, Viewed,
    };
    use sha2::Digest;
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships><Relationship Id="a" Type="x/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Kasse" r:id="s1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="s1" Type="x/worksheet" Target="a.xml"/></Relationships>"#,
        ),
        (
            "xl/a.xml",
            r#"<worksheet xmlns:r="r"><sheetData><row r="2"><c r="B2"><v>5</v></c></row></sheetData><drawing r:id="d"/></worksheet>"#,
        ),
        (
            "xl/_rels/a.xml.rels",
            r#"<Relationships><Relationship Id="d" Type="x/drawing" Target="d.xml"/></Relationships>"#,
        ),
        (
            "xl/d.xml",
            r#"<wsDr xmlns:a="a" xmlns:r="r"><oneCellAnchor><from><col>0</col><colOff>0</colOff><row>0</row><rowOff>0</rowOff></from><ext cx="127000" cy="127000"/><pic><blipFill><a:blip r:embed="i"/></blipFill><spPr/></pic></oneCellAnchor>
            <oneCellAnchor><from><col>0</col><colOff>0</colOff><row>9</row><rowOff>0</rowOff></from><ext cx="1270000" cy="127000"/><sp><spPr/><txBody><a:p><a:r><a:t>Hinweis</a:t></a:r></a:p></txBody></sp></oneCellAnchor></wsDr>"#,
        ),
        (
            "xl/_rels/d.xml.rels",
            r#"<Relationships><Relationship Id="i" Type="x/image" Target="a.png"/></Relationships>"#,
        ),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(text.as_bytes())?;
    }
    zip.start_file("xl/a.png", zip::write::SimpleFileOptions::default())?;
    zip.write_all(include_bytes!("../../pictures/tests/data/color.png"))?;
    let bytes = zip.finish()?.into_inner();
    let folder = Folder::new("xlsx")?;
    let path = folder.0.join("described.xlsx");
    std::fs::write(&path, &bytes)?;
    let cmd = helper_command()?;
    let mut view = Drawing::open(
        std::fs::File::open(&path)?,
        sha2::Sha256::digest(&bytes).into(),
        SHEETS,
        &cmd,
        jsr_engine::Bounds::default().scans(),
        1_000_000,
    )?
    .map_err(|_| "input refused")?
    .with_whole_view();
    assert_eq!(view.start(|_| {})?, Ok(()));
    let mut points = 0;
    let mut told = |ask, n| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        match view.view(ask, n, 0)? {
            Viewed::Answer { notes, rgb, .. } => {
                points = rgb.len();
                Ok(serde_json::from_str(&notes)?)
            }
            other => Err(format!("{other:?}").into()),
        }
    };
    let about = told(ASK_SIZES, 0)?;
    assert_eq!(
        (&about["pieces"], &about["sheets"][0]["name"]),
        (&1.into(), &"Kasse".into())
    );
    // What lies on its cells is asked for as often as it comes into sight.
    let one = told(ASK_DRAW, 1)?;
    assert_eq!(one["items"][0]["fill"]["picture"], 0);
    assert_eq!(one, told(ASK_DRAW, 1)?);
    assert_eq!(told(ASK_WORDS, 2)?["text"], "Hinweis\n");
    assert!(told(ASK_DRAW, 3).is_err() && told(ASK_WORDS, 3).is_err());
    assert!(told(ASK_PICTURE, 7).is_err(), "no such picture");
    let about = told(ASK_PICTURE, 0)?;
    assert_eq!(
        told(ASK_FORM, 1)?,
        serde_json::json!([[0, 2, [[2, 0, "g", "5"]]]])
    );
    assert!(told(ASK_FORM, 1).is_err(), "each part comes once");
    assert!(told(ASK_FORM, 2).is_err());
    told(ASK_PICTURE, 0)?;
    assert!(points > 0, "{about}");
    Ok(())
}

/// What hangs on one mail of a mailbox comes under its own name, and only on request.
#[test]
fn a_mail_gives_the_names_of_its_pictures_and_then_each() -> Result<(), Box<dyn std::error::Error>>
{
    use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, Drawing, Viewed};
    use sha2::Digest;
    let photo = include_bytes!("data/evidence/orchard.png");
    let mut mailbox = Vec::new();
    for name in ["boat.png", "jetty.png"] {
        let head = format!(
            "From a@example.net Mon Jun  2 10:00:00 2025\nSubject: {name}\n\
             Content-Type: multipart/mixed; boundary=b\n\n--b\n\nLook\n--b\n\
             Content-Type: image/png; name=\"{name}\"\nContent-Transfer-Encoding: binary\n\n"
        );
        mailbox.extend(head.as_bytes());
        mailbox.extend(photo);
        mailbox.extend(b"\n--b--\n\n");
    }
    let path = std::env::temp_dir().join(format!("jsr-mails-{}.mbox", std::process::id()));
    std::fs::write(&path, &mailbox)?;
    let open = || -> Result<Drawing, Box<dyn std::error::Error>> {
        let mut view = Drawing::open(
            std::fs::File::open(&path)?,
            sha2::Sha256::digest(&mailbox).into(),
            "mbox",
            &helper_command()?,
            jsr_engine::Bounds::default().scans(),
            1_000_000,
        )?
        .map_err(|_| "input refused")?
        .with_whole_view();
        assert_eq!(view.start(|_| {})?, Ok(()));
        Ok(view)
    };
    let mut view = open()?;
    let Viewed::Answer { notes, .. } = view.view(ASK_SIZES, 2, 0)? else {
        return Err("no list".into());
    };
    let told: serde_json::Value = serde_json::from_str(&notes)?;
    assert_eq!(told, serde_json::json!({"inside":[["jetty.png", 1]]}));
    let Viewed::Answer { width, height, .. } = view.view(ASK_DRAW, 1, 480)? else {
        return Err("no picture".into());
    };
    assert!((480..960).contains(&width) && height * 3 == width * 2);
    for beyond in [0, 2] {
        assert!(matches!(
            view.view(ASK_DRAW, beyond, 480)?,
            Viewed::Failed(_)
        ));
    }
    // A mail that is not there gives none, never those of another one.
    assert!(!matches!(
        open()?.view(ASK_SIZES, 3, 0)?,
        Viewed::Answer { .. }
    ));
    Ok(())
}
