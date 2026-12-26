//! A narrow, visible printed picture on an ordinary slide. Never enumerate pictures in the
//! archive: a deleted, covered, cropped, off-slide or linked picture need not be visible.
use crate::{
    Error, Limits,
    package::{Package, Rel},
    readers::{load, root},
    xml::{Clock, xml_err},
};
use quick_xml::{
    NsReader,
    events::{BytesStart, Event},
    name::{Namespace, ResolveResult},
};
use std::io::{Read, Seek};

const P: [&str; 2] = [
    "http://schemas.openxmlformats.org/presentationml/2006/main",
    "http://purl.oclc.org/ooxml/presentationml/main",
];
const A: [&str; 2] = [
    "http://schemas.openxmlformats.org/drawingml/2006/main",
    "http://purl.oclc.org/ooxml/drawingml/main",
];
const R: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://purl.oclc.org/ooxml/officeDocument/relationships",
];
type Pair = (i64, i64);

/// Size and actual placement in the presentation's own slide coordinates (EMU).
pub struct SlidePicture {
    pub slide: (u64, u64),
    pub origin: (u64, u64),
    pub extent: (u64, u64),
    pub bytes: Vec<u8>,
}
struct Shape {
    id: Option<String>,
    off: Option<Pair>,
    ext: Option<Pair>,
    usable: bool,
    visible: bool,
    rectangle: bool,
    stretched: bool,
}
impl Shape {
    fn new() -> Self {
        Self {
            id: None,
            off: None,
            ext: None,
            usable: true,
            visible: true,
            rectangle: false,
            stretched: false,
        }
    }
}
fn ns(r: &ResolveResult<'_>, names: &[&str]) -> bool {
    matches!(r, ResolveResult::Bound(Namespace(v)) if names.iter().any(|n| n == v))
}
fn attr(e: &BytesStart<'_>, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|x| x.into_owned())
        })
}
fn pair(e: &BytesStart<'_>, a: &str, b: &str) -> Option<Pair> {
    Some((attr(e, a)?.parse().ok()?, attr(e, b)?.parse().ok()?))
}
fn unturned(e: &BytesStart<'_>) -> bool {
    ["rot", "flipH", "flipV"]
        .iter()
        .all(|k| attr(e, k).is_none_or(|v| matches!(v.as_str(), "0" | "false")))
}
fn relation<'a>(links: &'a [Rel], id: &str, kind: &str) -> Option<&'a str> {
    let mut matching = links.iter().filter(|r| r.id == id);
    let rel = matching.next()?;
    (matching.next().is_none()
        && R.iter().any(|prefix| {
            rel.kind
                .strip_prefix(prefix)
                .and_then(|s| s.strip_prefix('/'))
                == Some(kind)
        }))
    .then_some(rel.target.as_str())
}
/// Only the topmost object: even if an earlier box appears disjoint, text may overflow or
/// a group may put content over it. Ignore pictures under covers rather than read them.
fn shape(xml: &str, limits: &Limits, size: Pair) -> Result<Option<Shape>, Error> {
    let mut r = NsReader::from_str(xml);
    let mut clock = Clock::new(limits);
    // Keep only element classes needed for the path, not unbounded names from the file.
    let mut stack: Vec<&'static str> = Vec::new();
    let mut last = None;
    let mut trees = 0;
    let mut eligible = true;
    loop {
        clock.tick()?;
        let ev = r.read_event().map_err(xml_err)?;
        let empty = matches!(ev, Event::Empty(_));
        match ev {
            Event::Start(e) | Event::Empty(e) => {
                if stack.len() >= limits.max_depth {
                    return Err(Error::TooLarge("xml depth"));
                }
                let local = e.local_name();
                let (domain, _) = r.resolver().resolve_element(e.name());
                let name = match (ns(&domain, &P), ns(&domain, &A), local.as_ref()) {
                    (true, _, s) => match s {
                        "sld" => "slide",
                        "cSld" => "content",
                        "spTree" => "tree",
                        "grpSpPr" => "group-properties",
                        "pic" => "picture",
                        "nvPicPr" => "nonvisual",
                        "cNvPr" => "name",
                        "cNvPicPr" => "specific",
                        "nvPr" => "application",
                        "blipFill" => "fill",
                        "spPr" => "properties",
                        "timing" => "timeline",
                        _ => "other",
                    },
                    (_, true, s) => match s {
                        "xfrm" => "transform",
                        "off" => "origin",
                        "ext" => "extent",
                        "chOff" => "child-origin",
                        "chExt" => "child-extent",
                        "prstGeom" => "geometry",
                        "avLst" => "guides",
                        "noFill" => "no-fill",
                        "ln" => "outline",
                        "picLocks" => "locks",
                        "blip" => "source",
                        "srcRect" => "crop",
                        "stretch" => "stretch",
                        "fillRect" => "fill-rect",
                        _ => "other",
                    },
                    _ => "other",
                };
                if name == "timeline" {
                    eligible = false;
                }
                if stack.is_empty()
                    && (name != "slide"
                        || attr(&e, "show").is_some_and(|s| !matches!(s.as_str(), "1" | "true")))
                {
                    return Ok(None);
                }
                if stack == ["slide", "content"] && name == "tree" {
                    trees += 1;
                }
                if stack == ["slide", "content", "tree"] {
                    last = (name == "picture").then(Shape::new);
                }
                stack.push(name);
                if let ["slide", "content", "tree", "group-properties", rest @ ..] = &*stack {
                    // The slide's root group can transform its entire coordinate system.
                    match rest {
                        [] => {}
                        ["transform"] => eligible &= unturned(&e),
                        ["transform", "origin" | "child-origin"] => {
                            eligible &= pair(&e, "x", "y") == Some((0, 0))
                        }
                        ["transform", "extent" | "child-extent"] => {
                            eligible &= pair(&e, "cx", "cy") == Some((0, 0))
                        }
                        _ => eligible = false,
                    }
                }
                if let ["slide", "content", "tree", "picture", rest @ ..] = &*stack
                    && let Some(s) = &mut last
                {
                    match rest {
                        []
                        | ["nonvisual"]
                        | ["nonvisual", "specific" | "application"]
                        | ["nonvisual", "specific", "locks"]
                        | ["fill"]
                        | ["properties"]
                        | ["properties", "no-fill"]
                        | ["properties", "outline", "no-fill"]
                        | ["properties", "geometry", "guides"] => {}
                        ["nonvisual", "name"] => {
                            s.visible &= attr(&e, "hidden")
                                .is_none_or(|v| matches!(v.as_str(), "0" | "false"))
                        }
                        ["fill", "source"] => {
                            if s.id.is_some() {
                                s.usable = false;
                            }
                            for a in e.attributes().flatten() {
                                let (domain, local) = r.resolver().resolve_attribute(a.key);
                                if ns(&domain, &R) && local.as_ref() == "embed" {
                                    s.id = a
                                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                        .ok()
                                        .map(|s| s.into_owned());
                                }
                                if local.as_ref() == "link" {
                                    s.usable = false;
                                }
                            }
                        }
                        ["fill", "stretch"] => s.stretched = true,
                        ["fill", "crop"] | ["fill", "stretch", "fill-rect"] => {
                            s.usable &= ["l", "r", "t", "b"]
                                .iter()
                                .all(|k| attr(&e, k).is_none_or(|v| v == "0" || v == "0%"));
                        }
                        ["properties", "transform"] => s.usable &= unturned(&e),
                        ["properties", "transform", "origin"] => s.off = pair(&e, "x", "y"),
                        ["properties", "transform", "extent"] => s.ext = pair(&e, "cx", "cy"),
                        ["properties", "geometry"] => {
                            s.rectangle = attr(&e, "prst").as_deref() == Some("rect")
                        }
                        ["properties", "outline"] => {
                            s.usable &= attr(&e, "w").as_deref() == Some("0")
                        }
                        _ => s.usable = false,
                    }
                }
                if empty {
                    stack.pop();
                }
            }
            Event::End(_) => {
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(last.filter(|s| {
        eligible
            && trees == 1
            && s.usable
            && s.visible
            && s.rectangle
            && s.stretched
            && s.id.is_some()
            && s.off.zip(s.ext).is_some_and(|((x, y), (w, h))| {
                x >= 0
                    && y >= 0
                    && w > 0
                    && h > 0
                    && x.checked_add(w).is_some_and(|v| v <= size.0)
                    && y.checked_add(h).is_some_and(|v| v <= size.1)
            })
    }))
}
fn target<'a>(shape: &Shape, links: &'a [Rel]) -> Option<&'a str> {
    let target = relation(links, shape.id.as_deref()?, "image")?;
    let (_, ext) = target.rsplit_once('.')?;
    ["png", "jpg", "jpeg"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e))
        .then_some(target)
}
/// Check markup and local relationships only; ordinary native indexing doesn't decode pixels.
pub(crate) fn listed(xml: &str, limits: &Limits, size: Pair, links: &[Rel]) -> Result<bool, Error> {
    Ok(shape(xml, limits, size)?.is_some_and(|s| target(&s, links).is_some()))
}
/// Recheck the same slide identity and its visible picture in the private, bounded drawing
/// helper. No external relationship is opened, and no title, notes or other pictures leak in.
pub fn read<Rd: Read + Seek>(
    input: Rd,
    number: usize,
    limits: &Limits,
) -> Result<Option<SlidePicture>, Error> {
    let mut pkg = Package::open(input, limits)?;
    let root_links = pkg.rels("")?;
    let main = root_links
        .iter()
        .find(|r| {
            R.iter()
                .any(|base| r.kind == format!("{base}/officeDocument"))
        })
        .map_or("ppt/presentation.xml", |r| r.target.as_str());
    let xml = load(&mut pkg, main)?;
    root(&xml, "presentation", P[0], limits)?;
    let (slides, size) = crate::pptx::slide_list(&xml, limits)?;
    let Some((id, size)) = number.checked_sub(1).and_then(|i| slides.get(i)).zip(size) else {
        return Ok(None);
    };
    let links = pkg.rels(main)?;
    let Some(slide) = relation(&links, id, "slide") else {
        return Ok(None);
    };
    let xml = load(&mut pkg, slide)?;
    let Some(shape) = shape(&xml, limits, size)? else {
        return Ok(None);
    };
    let links = pkg.rels(slide)?;
    let Some(media) = target(&shape, &links) else {
        return Ok(None);
    };
    let Some(bytes) = pkg.part_bytes(media)? else {
        return Ok(None);
    };
    let (Some((x, y)), Some((w, h))) = (shape.off, shape.ext) else {
        return Ok(None);
    };
    Ok(Some(SlidePicture {
        slide: (size.0 as u64, size.1 as u64),
        origin: (x as u64, y as u64),
        extent: (w as u64, h as u64),
        bytes,
    }))
}
