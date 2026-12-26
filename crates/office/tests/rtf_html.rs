//! HTML recovered from message RTF ([MS-OXRTFEX] 2.1.3.1.4.2, 2.2.3.2): `\par` and `\line`
//! inside an `\htmltag` group are CRLF and `\tab` is a tab, so words either side stay apart.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

fn words(rtf: &str) -> Vec<String> {
    let d = jsr_office::rtf::read_message(rtf.as_bytes(), &jsr_office::Limits::default()).unwrap();
    d.text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn breaks_and_tabs_inside_html_tags_separate_words() {
    let rtf = r"{\rtf1\ansi\fromhtml1 {\*\htmltag <p>Alphapar\par Betapar\line Gammaline\tab Deltatab</p>}}";
    assert_eq!(words(rtf), ["Alphapar", "Betapar", "Gammaline", "Deltatab"]);
}
