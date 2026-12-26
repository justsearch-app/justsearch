use jsr_extract::{Kind, Limits, extract_file};
use std::io::Write;

/// A PDF of one page per content stream, with `F1` a Helvetica whose codes `A` to `L` map to
/// twelve Thai letters (the ToUnicode map), and `F2` plain Helvetica.
fn thai_pdf(contents: &[&str]) -> Vec<u8> {
    let letters = "ประกาศกรมพัฒ".chars().collect::<Vec<_>>();
    let pairs: String = letters
        .iter()
        .enumerate()
        .map(|(i, c)| format!("<{:02x}> <{:04x}> ", 0x41 + i, *c as u32))
        .collect();
    let cmap = format!(
        "begincmap 1 begincodespacerange <00> <ff> endcodespacerange {} beginbfchar {pairs}endbfchar endcmap",
        letters.len()
    );
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 4 0 R >>".into(),
        format!(
            "<< /Length {} >>\nstream\n{cmap}\nendstream",
            cmap.len() + 1
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let mut kids = Vec::new();
    for content in contents {
        let page = objects.len() + 1;
        kids.push(format!("{page} 0 R"));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 5 0 R >> >> /Contents {} 0 R >>",
            page + 1
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len() + 1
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

/// U6, D5: a page's index words for the recognition decision are counted as before, with a run of Thai letters as one word, though the index stores each letter.
#[test]
fn page_words_count_unspaced_runs_as_before() -> Result<(), Box<dyn std::error::Error>> {
    // Page 1: twelve Thai letters in one run, a stamp-like line: one word, so recognized.
    // Page 2: the same run and nine Latin words: ten words, so not recognized.
    let bytes = thai_pdf(&[
        "BT /F1 12 Tf 72 700 Td (ABCDEFGHIJKL) Tj ET",
        "BT /F1 12 Tf 72 700 Td (ABCDEFGHIJKL) Tj ET \
         BT /F2 12 Tf 72 600 Td (one two three four five six seven eight nine) Tj ET",
    ]);
    let path = std::env::temp_dir().join(format!("jsr-unspaced-{}.pdf", std::process::id()));
    std::fs::File::create(&path)?.write_all(&bytes)?;
    let result = extract_file(std::fs::File::open(&path)?, Kind::Pdf, &Limits::default());
    std::fs::remove_file(&path)?;
    let got = result.map_err(|e| e.reason)?;
    assert!(got.text.contains("ประกาศกรมพัฒ"), "{}", got.text);
    assert_eq!(got.to_recognize, [1]);
    // Page 1 has a word of its own: it is not bare.
    assert_eq!(got.evidence, None);
    Ok(())
}
