//! Live OOXML relationships. A relationship target is always an internal package part.
use crate::{
    Error, Limits,
    embedding::{self, EmbeddedReader, Objects, Reading, Route},
    package::{Package, Rel},
    readers::{Output, Xml, rel_id, walk_all},
    xml::attr,
};
use std::io::{Read, Seek};

#[derive(Clone, Default)]
pub(crate) struct Reference {
    pub id: String,
    pub preview: Option<String>,
    pub linked: bool,
}

pub(crate) fn object<R: Read + Seek>(
    pkg: &mut Package<R>,
    links: &[Rel],
    item: Reference,
    out: &mut Output,
    l: &Limits,
    objs: &mut Objects<'_>,
    content_type: Option<&str>,
) -> Result<(), Error> {
    if item.linked {
        return Ok(());
    }
    let Some(rel) = links.iter().find(|r| r.id == item.id) else {
        return Ok(());
    };
    let expected = if content_type.is_some() {
        rel.kind.ends_with("/aFChunk")
    } else {
        rel.kind.ends_with("/oleObject") || rel.kind.ends_with("/package")
    };
    if !expected {
        return Ok(());
    }
    let key = rel.target.to_ascii_lowercase();
    let preview = objs.read(key, out, |a, room| {
        let Some(bytes) = pkg.object_bytes(&rel.target, a)? else {
            return Ok(Reading::Warning(
                "damaged embedded object: missing package part".into(),
            ));
        };
        let route = content_type.map_or(Route::Object, Route::AltChunk);
        a.reader.bytes(&bytes, route, a.level, room)
    })?;
    if preview
        && !out.cut
        && let Some(id) = item.preview
        && let Some(rel) = links
            .iter()
            .find(|r| r.id == id && r.kind.ends_with("/image"))
        && let Some(access) = objs.access
    {
        match preview_text(pkg, &rel.target, access, l) {
            Ok(Some(s)) if !s.trim().is_empty() => {
                if !out.text.is_empty() && !out.text.ends_with('\n') {
                    out.push("\n");
                }
                out.line(&s, false);
            }
            Ok(Some(_)) => {}
            Ok(None) => {}
            Err(Error::TooLarge("embed-bytes")) => objs.own("embed-bytes", embedding::BYTES),
            Err(Error::TimeLimit) => return Err(Error::TimeLimit),
            Err(_) => objs.warning("embedded preview", "damaged embedded object preview"),
        }
    }
    Ok(())
}

fn preview_text<R: Read + Seek>(
    pkg: &mut Package<R>,
    name: &str,
    a: EmbeddedReader<'_>,
    l: &Limits,
) -> Result<Option<String>, Error> {
    let ext = name.rsplit('.').next().unwrap_or_default();
    let decoder = if ext.eq_ignore_ascii_case("emf") {
        crate::pictures::emf_text
    } else if ext.eq_ignore_ascii_case("wmf") {
        crate::pictures::wmf_text
    } else {
        return Ok(None);
    };
    let bytes = pkg.picture_bytes(name, a)?;
    Ok(bytes.map(|b| decoder(&b, l)))
}

/// Inspect both branches for a preview but never use the fallback as an object reference.
pub(crate) fn presentation(xml: &str, l: &Limits) -> Result<Vec<Reference>, Error> {
    #[derive(Default)]
    struct Alternative {
        fallback: bool,
        start: usize,
        preview: Option<String>,
    }
    let mut result = Vec::<Reference>::new();
    let mut alternatives = Vec::<Alternative>::new();
    let mut current = None::<Reference>;
    walk_all(xml, l, |event| {
        match event {
            Xml::Start("AlternateContent", _) => alternatives.push(Alternative {
                start: result.len(),
                ..Alternative::default()
            }),
            Xml::Start("Fallback", _) => {
                if let Some(a) = alternatives.last_mut() {
                    a.fallback = true;
                }
            }
            Xml::End("AlternateContent") => {
                if let Some(a) = alternatives.pop()
                    && let Some(r) = result.get_mut(a.start)
                    && r.preview.is_none()
                {
                    r.preview = a.preview;
                }
            }
            Xml::Start("oleObj", e) => {
                current = Some(Reference {
                    id: rel_id(e),
                    linked: attr(e, "link").is_some(),
                    ..Reference::default()
                })
            }
            Xml::Start("link", _) => {
                if let Some(r) = &mut current {
                    r.linked = true;
                }
            }
            Xml::Start("blip", e) => {
                if let Some(r) = &mut current {
                    r.preview = attr(e, "embed");
                } else if let Some(a) = alternatives
                    .last_mut()
                    .filter(|a| a.fallback && result.len() > a.start)
                {
                    a.preview = attr(e, "embed");
                }
            }
            Xml::End("oleObj") => {
                if let Some(r) = current.take() {
                    if let Some(a) = alternatives.last_mut().filter(|a| a.fallback) {
                        a.preview = r.preview;
                    } else {
                        result.push(r);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(result)
}
