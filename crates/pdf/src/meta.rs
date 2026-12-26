//! Title and author: XMP metadata first (dc:title), as the current reader does; the Info
//! dictionary for the rest.

use crate::doc::Doc;
use crate::obj::{self, Obj};

/// Control characters and runs of whitespace become one space; empty becomes `None`.
pub(crate) fn clean(s: Option<String>) -> Option<String> {
    let s = s?
        .replace('\0', "")
        .split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if s.is_empty() { None } else { Some(s) }
}

/// Text of the first element named `tag` in XMP (e.g. dc:title), its first rdf:li if present.
/// Not an XML parser: anything with markup left inside is refused.
pub(crate) fn xmp_value(x: &str, tag: &str) -> Option<String> {
    let rest = x.get(x.find(&format!("<{tag}"))?..)?;
    let end = rest.find(&format!("</{tag}>"))?;
    let inner = rest.get(rest.find('>')? + 1..end)?;
    let inner = match inner.find("<rdf:li") {
        Some(p) => {
            let r = inner.get(p..)?;
            r.get(r.find('>')? + 1..r.find("</rdf:li>")?)?
        }
        None => inner,
    };
    let v = inner
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    if v.contains('<') { None } else { Some(v) }
}

pub(crate) fn title_author(d: &Doc) -> (Option<String>, Option<String>) {
    let info = d.rdict(d.trailer.get(b"Info"));
    let meta = |k: &[u8]| {
        info.as_ref()
            .and_then(|i| i.get(k))
            .map(|o| d.resolve(o))
            .and_then(|o| o.as_str().map(obj::text_string))
    };
    let mut title = None;
    let mut author = clean(meta(b"Author"));
    if let Some(Obj::Stream(s)) = d
        .catalog()
        .and_then(|c| c.get(b"Metadata").map(|o| d.resolve(o)))
        && let Some(x) = d.stream_data(&s)
    {
        let x = String::from_utf8_lossy(&x);
        title = clean(xmp_value(&x, "dc:title"));
        if author.is_none() {
            author = clean(xmp_value(&x, "dc:creator"));
        }
    }
    if title.is_none() {
        title = clean(meta(b"Title"));
    }
    (title, author)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xmp_title_from_a_list_item() {
        let x = r#"<dc:title><rdf:Alt><rdf:li xml:lang="x-default">A &amp; B</rdf:li></rdf:Alt></dc:title>"#;
        assert_eq!(xmp_value(x, "dc:title").as_deref(), Some("A & B"));
    }

    #[test]
    fn broken_xmp_gives_none_not_a_panic() {
        for x in [
            "<dc:title</dc:title>",
            "<dc:title>",
            "<dc:title><rdf:li</dc:title>",
            "<dc:title>a<b</dc:title>",
        ] {
            assert_eq!(xmp_value(x, "dc:title"), None, "{x}");
        }
    }

    #[test]
    fn metadata_is_cleaned() {
        assert_eq!(clean(Some(" a\u{0}\n\tb ".into())).as_deref(), Some("a b"));
        assert_eq!(clean(Some(" \n".into())), None);
    }
}
