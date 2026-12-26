use jsr_extract::{Kind, Limits, extract_file};
use std::io::Write;

fn pdf(contents: &[&str]) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let mut kids = Vec::new();
    for content in contents {
        let page = objects.len() + 1;
        kids.push(format!("{page} 0 R"));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            page + 1
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        kids.len()
    );
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let xref = bytes.len();
    bytes.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        bytes.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    bytes.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    bytes
}

fn read(bytes: &[u8], kind: Kind) -> Result<jsr_extract::Extracted, Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!(
        "jsr-recognition-{}-{}.tmp",
        std::process::id(),
        kind.name()
    ));
    let mut file = std::fs::File::create(&path)?;
    file.write_all(bytes)?;
    drop(file);
    let result = extract_file(std::fs::File::open(&path)?, kind, &Limits::default());
    std::fs::remove_file(path)?;
    result.map_err(|e| e.reason.into())
}

#[test]
fn pdf_recognition_uses_index_words_and_reached_physical_pages()
-> Result<(), Box<dyn std::error::Error>> {
    // The same cap is hit twice, with blank and sparse pages between. A capped page is still
    // reached: what was read of it has fewer than 10 words, so it is listed.
    let capped = format!(
        "{} BT /F1 12 Tf 72 700 Td (visible text) Tj ET",
        "q ".repeat(257)
    );
    let ten = "BT /F1 12 Tf 72 600 Td (well-known e-mail 3.14 foo_bar ab-cd) Tj ET";
    let nine = "BT /F1 12 Tf 72 500 Td (- -- = one two three four five six seven eight nine) Tj ET";
    let later_capped = capped.replace("visible text", "later visible words");
    let bytes = pdf(&[&capped, "", ten, nine, &later_capped, ""]);
    let got = read(&bytes, Kind::Pdf)?;
    assert_eq!(got.to_recognize, [1, 2, 4, 5, 6]);
    assert_eq!(got.outcome, "cut pdf-graphics-state-nesting");
    assert!(got.text.contains("visible text"));
    let blank = read(&pdf(&["", "", ""]), Kind::Pdf)?;
    assert_eq!(blank.outcome, "no-text");
    assert_eq!(blank.to_recognize, [1, 2, 3]);
    Ok(())
}

#[test]
fn a_short_right_to_left_page_with_text_enough_is_not_recognized()
-> Result<(), Box<dyn std::error::Error>> {
    // Codes a to z are Hebrew letters in F1; F2 is plain Helvetica.
    let cmap = "begincmap 1 begincodespacerange <00> <FF> endcodespacerange \
        1 beginbfrange <61> <7A> <05D0> endbfrange endcmap";
    let line =
        |font: &str, y: u32, text: &str| format!("BT /{font} 12 Tf 72 {y} Td ({text}) Tj ET ");
    let pages = [
        // Three words of fourteen letters, a picture book's line, then of thirteen.
        line("F1", 700, "abcde fghij klmn"),
        line("F1", 700, "abcde fghij klm"),
        // Nine words of another script, with more letters.
        line("F2", 700, "seven words of ordinary Latin text and more"),
        // Fourteen letters again, on a page that is mostly not right-to-left.
        line("F1", 700, "abcde fghij klmn") + &line("F2", 600, "Annual reports department"),
        // Text enough by the words, whatever the letters.
        line("F1", 700, "a b c d e f g h i j"),
    ];
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [6 0 R 8 0 R 10 0 R 12 0 R 14 0 R] /Count 5 >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 4 0 R >>".into(),
        format!(
            "<< /Length {} >>\nstream\n{cmap}\nendstream",
            cmap.len() + 1
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    for page in &pages {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 5 0 R >> >> /Contents {} 0 R >>",
            objects.len() + 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{page}\nendstream",
            page.len() + 1
        ));
    }
    let mut bytes = b"%PDF-1.4\n".to_vec();
    for (i, object) in objects.iter().enumerate() {
        bytes.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    bytes.extend(b"trailer\n<< /Root 1 0 R >>\n");
    let listed = |bytes: Vec<u8>, kind| {
        let limits = Limits::default();
        let until = std::time::Instant::now() + limits.time;
        jsr_extract::extract_stream(std::io::Cursor::new(bytes), kind, &limits, until)
            .map(|d| d.to_recognize)
            .map_err(|e| e.reason)
    };
    assert_eq!(listed(bytes.clone(), Kind::Pdf)?, [2, 3, 4]);
    // A PDF inside an archive keeps its earlier reading and so its earlier pages.
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("pages.pdf", zip::write::SimpleFileOptions::default())?;
    zip.write_all(&bytes)?;
    let zipped = zip.finish()?.into_inner();
    assert_eq!(listed(zipped, Kind::Zip)?, [1, 2, 3, 4]);
    Ok(())
}

fn tiff(count: u32) -> Vec<u8> {
    let directory_size = 2 + 9 * 12 + 4;
    let pixel = 8 + count * directory_size;
    let mut bytes = b"II*\0".to_vec();
    bytes.extend(8u32.to_le_bytes());
    for i in 0..count {
        bytes.extend(9u16.to_le_bytes());
        for (tag, kind, value) in [
            (256u16, 4u16, 1u32),
            (257, 4, 1),
            (258, 3, 8),
            (259, 3, 1),
            (262, 3, 1),
            (273, 4, pixel),
            (277, 3, 1),
            (278, 4, 1),
            (279, 4, 1),
        ] {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        let next = if i + 1 < count {
            8 + (i + 1) * directory_size
        } else {
            0
        };
        bytes.extend(next.to_le_bytes());
    }
    bytes.push(128);
    bytes
}

#[test]
fn picture_reader_counts_every_directory() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = tiff(16_385);
    let got = read(&bytes, Kind::Picture)?;
    assert_eq!(got.outcome, "no-text");
    assert_eq!(got.to_recognize, (1..=16_385).collect::<Vec<_>>());
    // Counting does not make an unreachable drawing page a file-wide failure.
    assert!(matches!(
        jsr_pictures::page(&bytes, 16_385, jsr_pictures::Settings::default()),
        Err(jsr_pictures::Error::Failed(_))
    ));
    for next in [8u32, u32::MAX] {
        let mut broken = tiff(1);
        broken[118..122].copy_from_slice(&next.to_le_bytes());
        assert!(read(&broken, Kind::Picture).is_err());
    }
    for bytes in [
        include_bytes!("../../pictures/tests/data/color.png").as_slice(),
        include_bytes!("../../pictures/tests/data/turned.jpeg").as_slice(),
    ] {
        let got = read(bytes, Kind::Picture)?;
        assert_eq!(got.outcome, "no-text");
        assert_eq!(got.to_recognize, [1]);
    }
    Ok(())
}
