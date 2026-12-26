//! Title and author from the core properties part (ECMA-376 Part 2, 11).

use quick_xml::NsReader;
use quick_xml::events::Event;

use crate::xml::{Clock, push_ref, xml_err};
use crate::{Error, Limits};

/// Title and author from the core properties part (Part 2, 11).
pub(crate) fn core_properties(
    xml: &str,
    limits: &Limits,
) -> Result<(Option<String>, Option<String>), Error> {
    let mut reader = NsReader::from_str(xml);
    let (mut title, mut author) = (None, None);
    let mut field: Option<u8> = None;
    let mut buf = String::new();
    let mut depth = 0usize;
    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        match reader.read_event().map_err(xml_err)? {
            Event::Start(e) => {
                depth += 1;
                if depth > limits.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                field = match e.local_name().as_ref() {
                    "title" => Some(0),
                    "creator" => Some(1),
                    _ => None,
                };
                buf.clear();
            }
            Event::Text(t) => {
                if field.is_some() {
                    buf.push_str(&t.xml10_content());
                }
            }
            Event::CData(t) => {
                if field.is_some() {
                    buf.push_str(&t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if field.is_some() {
                    push_ref(&mut buf, &r);
                }
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                match field.take() {
                    Some(0) => title = Some(std::mem::take(&mut buf)),
                    Some(1) => author = Some(std::mem::take(&mut buf)),
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let cap = |s: Option<String>| {
        s.filter(|s| !s.is_empty())
            .map(|s| s.chars().take(512).collect())
    };
    Ok((cap(title), cap(author)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_creator_are_read_and_capped() {
        let long = "x".repeat(600);
        let xml = format!(
            r#"<cp:coreProperties xmlns:cp="c" xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:title>A &amp; B</dc:title><dc:creator>{long}</dc:creator></cp:coreProperties>"#
        );
        let (t, a) = core_properties(&xml, &Limits::default()).unwrap();
        assert_eq!(t.as_deref(), Some("A & B"));
        assert_eq!(a.map(|a| a.chars().count()), Some(512));
    }

    #[test]
    fn nesting_beyond_the_limit_is_refused() {
        let xml = "<a>".repeat(20);
        let limits = Limits {
            max_depth: 10,
            ..Limits::default()
        };
        assert!(matches!(
            core_properties(&xml, &limits),
            Err(Error::TooLarge(_))
        ));
    }
}
