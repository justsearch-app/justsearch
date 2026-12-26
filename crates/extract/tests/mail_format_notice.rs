//! Invented, locally saved messages; the fixtures contain no remote resources.
use jsr_extract::{Kind, Limits, extract_stream};
use std::{
    io::Cursor,
    time::{Duration, Instant},
};
fn reading(plain: &str, html: &str) -> Result<String, String> {
    let msg = format!(
        "From: Example Hall\r\nSubject: Invitation\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=STATION\r\n\r\n--STATION\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{plain}\r\n--STATION\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n--STATION--\r\n"
    );
    extract_stream(
        Cursor::new(msg),
        Kind::Mail,
        &Limits::default(),
        Instant::now() + Duration::from_secs(5),
    )
    .map(|got| got.text)
    .map_err(|why| why.reason)
}
#[test]
fn one_local_part_can_supply_the_missing_word_in_an_unmistakable_notice() -> Result<(), String> {
    let plain = "Your booking is confirmed. Please see the formatted version for your gate and arrival details.";
    let rich = "<html><body style=\"font:18px sans-serif\"><p>Your booking is confirmed.</p><table><tr><th>Gate</th><th>Arrival</th></tr><tr><td>Fliederbogen</td><td>14:35</td></tr></table></body></html>";
    let got = reading(plain, rich)?;
    assert!(
        got.contains("Fliederbogen") && got.contains("14:35"),
        "{got}"
    );
    assert_eq!(got.matches("Your booking is confirmed").count(), 1);
    assert!(!got.contains("formatted version"));
    let got = reading(
        "Bitte öffnen Sie die HTML-Version dieser Nachricht für die Einzelheiten.",
        "<html><body><p>Die Ausstellung im Kupfergarten beginnt am Dienstag.</p></body></html>",
    )?;
    assert!(
        got.contains("Kupfergarten") && !got.contains("HTML-Version"),
        "{got}"
    );
    let got = reading(
        "Please view the HTML version of this message.",
        "<p>New opening: River Room at the old foundry.</p>",
    )?;
    assert!(
        got.contains("foundry") && !got.contains("HTML version"),
        "{got}"
    );
    Ok(())
}
#[test]
fn a_richer_looking_alternative_does_not_override_real_plain_details() -> Result<(), String> {
    let rich = "<p>The gate is open. The key is copper. Come at eight.</p>";
    let ambiguous = "The gate is open? Please view the HTML version of this message.";
    assert!(reading(ambiguous, rich)?.contains(ambiguous));
    for plain in [
        "The gate is closed.",
        "See the formatted version. The gate is NOT open.",
        "Please see the formatted version at 11:45.",
        "The key is copper. Please do not view the HTML version.",
        "Keep the plain receipt. Please view the HTML version of this message.",
    ] {
        let got = reading(plain, rich)?;
        assert!(
            got.contains(plain) && !got.contains("Come at eight"),
            "{plain} -> {got}"
        );
    }
    Ok(())
}
#[test]
fn uncertain_or_nonvisible_extra_words_keep_the_plain_notice() -> Result<(), String> {
    let plain = "Please view the HTML version of this message.";
    for rich in [
        "<html><head><title>Standalone long content from the heading</title></head><body></body></html>",
        "<p>OK</p>",
        "<p hidden>Five words belong only to a hidden preview.</p>",
        "<p style=\"display:none\">The hidden garden opens in July.</p>",
        "<body><template><p>The private rehearsal starts at twelve.</p></template></body>",
        "<script>ordinary test label from local script</script>",
        "<p><img alt=\"The missing fox crosses the river\"/></p>",
    ] {
        assert!(reading(plain, rich)?.contains(plain), "uncertain: {rich}");
    }
    Ok(())
}
