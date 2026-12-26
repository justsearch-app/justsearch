//! A page of its own in an older character set, as browsers and editors saved it for years.
use jsr_office::{Limits, html};

fn page(set: &str, body: &[u8]) -> Vec<u8> {
    let mut page = format!("<html><head><meta charset=\"{set}\"></head><body><p>").into_bytes();
    page.extend_from_slice(body);
    page.extend_from_slice(b"</p></body></html>");
    page
}

const PAGES: [(&str, &[u8], &str); 9] = [
    ("iso-8859-15", b"20 \xa4 f\xfcr \xa6kof", "20 € für Škof"),
    (
        "ISO-8859-2",
        b"Za\xbf\xf3\xb3\xe6 g\xea\xb6l\xb1",
        "Zażółć gęślą",
    ),
    (
        "iso-8859-7",
        b"\xca\xe1\xeb\xe7\xec\xdd\xf1\xe1",
        "Καλημέρα",
    ),
    ("iso-8859-9", b"I\xfe\xfdk \xf0", "Işık ğ"),
    ("windows-1250", b"\x8akoda", "Škoda"),
    ("windows-1251", b"\xcf\xf0\xe8\xe2\xe5\xf2", "Привет"),
    ("koi8-r", b"\xf0\xd2\xc9\xd7\xc5\xd4", "Привет"),
    ("koi8-u", b"\xf0\xd2\xc9\xd7\xa6\xd4", "Привіт"),
    ("ibm866", b"\x8f\xe0\xa8\xa2\xa5\xe2", "Привет"),
];

#[test]
fn a_page_of_its_own_is_read_in_the_sets_of_mails_and_text_files() {
    for (set, body, text) in PAGES {
        let bytes = page(set, body);
        let read = html::read_alone(&bytes[..], &Limits::default());
        assert_eq!(read.map(|d| d.text).ok().as_deref(), Some(text), "{set}");
        let declared = format!("<?xml version=\"1.0\" encoding=\"{set}\"?><html><body><p>",);
        let bytes = [declared.as_bytes(), body, b"</p></body></html>"].concat();
        let read = html::read_alone(&bytes[..], &Limits::default());
        assert_eq!(
            read.map(|d| d.text).ok().as_deref(),
            Some(text),
            "xml {set}"
        );
    }
}

#[test]
fn a_set_nobody_here_knows_is_still_refused_by_its_name() {
    for set in ["gb2312", "shift_jis", "iso-8859-16", "nonsense"] {
        let bytes = page(set, b"\xc4\xe3\xba\xc3");
        let error = html::read_alone(&bytes[..], &Limits::default()).map(|d| d.text);
        let error = error.map_err(|e| e.to_string());
        assert_eq!(
            error,
            Err(format!("not a readable html: unsupported charset {set}"))
        );
    }
}

#[test]
fn a_page_inside_another_file_is_read_as_before() {
    for (set, body, _) in PAGES {
        assert!(
            html::read(&page(set, body)[..], &Limits::default()).is_err(),
            "{set}"
        );
    }
}

#[test]
fn a_page_saved_anew_as_utf_8_under_its_old_name_is_not_garbled() {
    let bytes = page("iso-8859-15", "Müller & Söhne, 20 €".as_bytes());
    let read = html::read_alone(&bytes[..], &Limits::default()).map(|d| d.text);
    assert_eq!(read.ok().as_deref(), Some("Müller & Söhne, 20 €"));
}

/// What was read before keeps its text: also a page whose name for its set is wrong.
#[test]
fn a_page_that_was_read_before_keeps_its_text() {
    for (set, body) in [
        ("utf-8", "Grüße".as_bytes()),
        ("utf-8", b"Gr\xfc\xdfe"),
        ("windows-1252", b"\x93Gr\xfc\xdfe\x94 \x81"),
        ("iso-8859-1", "Grüße".as_bytes()),
        ("latin1", b"\x80 \xa4"),
        ("us-ascii", b"Gr\xfc\xdfe"),
        ("utf-16", b"a page"),
    ] {
        let bytes = page(set, body);
        let old = html::read(&bytes[..], &Limits::default()).map(|d| (d.text, d.warnings));
        let new = html::read_alone(&bytes[..], &Limits::default()).map(|d| (d.text, d.warnings));
        assert!(old.is_ok(), "{set}");
        assert_eq!(old.ok(), new.ok(), "{set}");
    }
}
