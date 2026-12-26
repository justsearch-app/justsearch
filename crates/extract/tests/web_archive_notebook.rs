use jsr_extract::{Kind, Limits, extract_stream};
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};

fn read(name: &str, body: &[u8], chars: usize) -> Result<jsr_extract::Extracted, String> {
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
fn the_saved_page_is_the_named_local_html_root_not_its_other_resources() -> Result<(), String> {
    let page = concat!(
        "Subject: Programme\r\nContent-Type: multipart/related; boundary=edge; start=\"<page>\"\r\n\r\n",
        "--edge\r\nContent-Type: text/css\r\nContent-Disposition: inline; filename=theme.css\r\nContent-ID: <stylesheet>\r\n\r\n",
        ".banner{ content: 'granite dragonfly' }\r\n--edge\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\nContent-ID: <page>\r\n\r\n",
        "<html><title>Quarterly programme</title><p>Meet at the lilac courtyard.</p><script>hidden granite heron</script></html>\r\n",
        "--edge\r\nContent-Type: text/html\r\nContent-Location: https://example.invalid/other\r\n\r\n<p>Unused honey ribbon</p>\r\n--edge--\r\n"
    );
    let r = read("Saved webpage.mhtml", page.as_bytes(), 800)?;
    assert!(r.text.contains("lilac courtyard"));
    for not in [
        "granite dragonfly",
        "granite heron",
        "Unused honey",
        "theme.css",
    ] {
        assert!(!r.text.contains(not));
    }
    let missing = page.replace("start=\"<page>\"", "start=\"<absent>\"");
    assert!(read("No primary page.mht", missing.as_bytes(), 800).is_err());
    Ok(())
}
#[test]
fn notebooks_have_every_written_source_and_note_but_no_execution_results_or_hidden_cells()
-> Result<(), String> {
    let notebook=br##"{"nbformat":4,"nbformat_minor":5,"metadata":{"note":"poppy cube"},"cells":[{"cell_type":"markdown","metadata":{},"source":["# Printed note\n","Tide watch"]},{"cell_type":"code","metadata":{},"source":"dock = \"plum dial\"","outputs":[{"text":"pink abacus"}]},{"cell_type":"markdown","metadata":{"jupyter":{"source_hidden":true}},"source":"folded lilac tile"},{"cell_type":"raw","source":"raw export only"}]}"##;
    let r = read("Voyage.ipynb", notebook, 1000)?;
    assert!(r.text.contains("Printed note\nTide watch") && r.text.contains("dock = \"plum dial\""));
    // Someone wrote the file's note and the raw cell. Earlier versions found both in a mail.
    assert!(r.text.contains("poppy cube") && r.text.contains("raw export only"));
    for not in ["pink abacus", "folded lilac tile"] {
        assert!(!r.text.contains(not));
    }
    let cut = read("Voyage.ipynb", notebook, 10)?;
    assert_eq!(cut.outcome, "cut chars");
    assert!(read("Wrong.ipynb", br#"{"nbformat":3,"worksheets":[]}"#, 1000).is_err());
    Ok(())
}
