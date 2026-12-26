//! Literal regressions from the second independent HTML/EPUB verification.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_office::{Document, Limits, epub, html};
use std::io::{Cursor, Write};

fn page(s: &str) -> Document {
    html::read(s.as_bytes(), &Limits::default()).unwrap()
}
fn book(
    container: &str,
    package: &str,
    encryption: Option<&str>,
) -> Result<Document, jsr_office::Error> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut parts = vec![
        ("META-INF/container.xml", container),
        ("book.opf", package),
        ("c.xhtml", "<html><body><p>Body</p></body></html>"),
    ];
    if let Some(s) = encryption {
        parts.push(("META-INF/encryption.xml", s));
    }
    for (name, s) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(s.as_bytes()).unwrap();
    }
    epub::read(
        Cursor::new(zip.finish().unwrap().into_inner()),
        &Limits::default(),
    )
}
const CONTAINER: &str = r#"<container><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const PACKAGE: &str = r#"<package xmlns:dc="http://purl.org/dc/elements/1.1/"><metadata><dc:title>Book</dc:title><dc:creator>Author</dc:creator></metadata><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#;

#[test]
fn references_and_whitespace_do_not_depend_on_text_chunk_boundaries() {
    let size = 1024 * 1024;
    for reference in ["&amp;Z", "&#38;Z", "&#x26;Z", "&NotEqualTilde;Z", "&amp Z"] {
        for tail in 1..reference.len() {
            let prefix = "a".repeat(size - tail);
            let expected = page(&format!("<p>{reference}</p>")).text;
            assert_eq!(
                page(&format!("<p>{prefix}{reference}</p>")).text,
                prefix + &expected,
                "{reference} split at {tail}"
            );
        }
    }
    let prefix = "a".repeat(size - 1);
    assert_eq!(
        page(&format!("<pre>{prefix}\r\nZ</pre>")).text,
        prefix.clone() + "\nZ"
    );
    assert_eq!(
        page(&format!("<p>{prefix} \n\t<b> &#32;Z</b></p>")).text,
        prefix + " Z"
    );
}
#[test]
fn unknown_xml_entities_in_author_attributes_are_retained_and_warned() {
    for dtd in ["", "<!DOCTYPE html [<!ENTITY local 'expanded'>]>"] {
        let d = page(&format!(
            r#"<?xml version="1.0"?>{dtd}<html><head><meta name="author" content="&local;"/></head><body>Body</body></html>"#
        ));
        assert_eq!(d.author.as_deref(), Some("&local;"));
        assert!(
            d.warnings.iter().any(|s| s.contains("unknown XML entity")),
            "{:?}",
            d.warnings
        );
    }
}
#[test]
fn unknown_package_title_and_creator_entities_are_retained_and_summarised() {
    for field in ["Book", "Author"] {
        let package = PACKAGE.replace(field, &"&local;".repeat(25));
        let d = book(CONTAINER, &package, None).unwrap();
        assert_eq!(
            if field == "Book" { d.title } else { d.author }.unwrap(),
            "&local;".repeat(25)
        );
        assert_eq!(d.warnings.len(), 21);
        assert!(
            d.warnings
                .last()
                .unwrap()
                .contains("5 further warnings (25 total)")
        );
    }
}
#[test]
fn malformed_xml_restarts_once_even_after_the_character_bound() {
    for damage in [
        "<![CDATA[discarded]]>",
        "extra",
        "<second/>",
        "<!--bad--comment-->",
    ] {
        let s = format!(r#"<?xml version="1.0"?><html><body><p>Body</p></body></html>{damage}"#);
        for max_chars in [1, 100] {
            let d = html::read(
                s.as_bytes(),
                &Limits {
                    max_chars,
                    ..Limits::default()
                },
            )
            .unwrap();
            let expected = page(&s.replace("<?xml version=\"1.0\"?>", "")).text;
            assert_eq!(d.text, expected.chars().take(max_chars).collect::<String>());
            assert!(
                d.warnings.iter().any(|s| s.contains("malformed XML")),
                "{damage}"
            );
        }
    }
}
#[test]
fn malformed_container_fails_naming_container() {
    let e = book(
        &(CONTAINER.to_owned() + "<![CDATA[invalid]]>"),
        PACKAGE,
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("container.xml"), "{e}");
}
#[test]
fn malformed_package_fails_naming_package() {
    let e = book(
        CONTAINER,
        &(PACKAGE.to_owned() + "<![CDATA[invalid]]>"),
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("book.opf"), "{e}");
}
#[test]
fn malformed_encryption_fails_naming_encryption() {
    let e = book(CONTAINER, PACKAGE, Some("<encryption/><![CDATA[invalid]]>"))
        .unwrap_err()
        .to_string();
    assert!(e.contains("META-INF/encryption.xml"), "{e}");
}
#[test]
fn the_first_author_meta_decides_even_without_content() {
    assert_eq!(page(r#"<head><meta name="author"><meta name="author" content="SECOND"/></head><body>Body</body>"#).author, None);
}
#[test]
fn empty_table_cells_keep_interior_tabs_and_trim_line_edges() {
    for declaration in ["", "<?xml version=\"1.0\"?>"] {
        for (cells, expected) in [
            ("<td>A</td><td></td><td>C</td>", "A\t\tC"),
            ("<td/><td>A</td><td/><td/>", "A"),
            ("<td>A</td><td/><td><p>B</p><p>C</p></td>", "A\t\tB C"),
        ] {
            assert_eq!(
                page(&format!(
                    "{declaration}<html><body><table><tr>{cells}</tr></table></body></html>"
                ))
                .text,
                expected
            );
        }
    }
}

#[test]
fn xml_lexical_well_formedness_is_checked_without_resolving_entities() {
    for body in [
        "<1bad/>",
        "<p a='<'/>",
        "<p a='&broken'/>",
        "<p a='&#0;'/>",
        "<p>&#xD800;</p>",
        "<p>&bad name;</p>",
        "<p>]]></p>",
        "<p>\u{1}</p>",
        "<?XML invalid?>",
        "<!DOCTYPE nested>",
        "<?xml version='1.0'?>",
    ] {
        let d = page(&format!(
            "<?xml version='1.0'?><html><body>{body}</body></html>"
        ));
        assert!(
            d.warnings.iter().any(|s| s.contains("malformed XML")),
            "{body}"
        );
    }
    for declaration in [
        "<?xml?>",
        "<?xml version='9.0'?>",
        "<?xml version='1.0' extra='yes'?>",
        "<!--before--><?xml version='1.0'?>",
    ] {
        // The comment-leading case is forced XML by an EPUB, rather than the page selector.
        let bad = declaration.to_owned() + CONTAINER;
        assert!(book(&bad, PACKAGE, None).is_err(), "{declaration}");
    }
    let d = page(
        "<?xml version='1.0'?><html><!--valid--><?valid x?><body><p>&unknown;</p></body></html><!--after-->",
    );
    assert_eq!(d.text, "&unknown;");
    assert_eq!(d.warnings, ["unknown XML entity retained literally"]);
    assert_eq!(
        page("<?xml version='1.0'?><html><body><pre>A&#13;&#10;B</pre></body></html>").text,
        "A\nB"
    );
}
