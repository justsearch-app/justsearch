//! Bounded PresentationML reader. Slides own their notes, comments and page provenance.
use crate::hidden::{HIDDEN_SHAPE, HIDDEN_SLIDE, NOT_IN_VIEW, OFF_SLIDE};
use crate::readers::{SlideShape, Xfrm};
use crate::{
    Document, Error, Limits,
    package::Package,
    readers::{self, Output, Xml, load, optional, rels, walk},
    xml::attr,
};
use std::io::{Read, Seek};
pub const VERSION: &str = "3";
pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Document, Error> {
    read_with(input, limits, None)
}
pub fn read_with<R: Read + Seek>(
    input: R,
    limits: &Limits,
    access: Option<crate::embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    readers::read(input, limits, "pptx", access)
}
pub fn read_path(path: &std::path::Path, limits: &Limits) -> Result<Document, Error> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > limits.max_input_bytes {
        return Err(Error::TooLarge("input file size"));
    }
    read(std::io::BufReader::new(file), limits)
}
pub(crate) fn presentation<R: Read + Seek>(
    pkg: &mut Package<R>,
    main: &str,
    xml: &str,
    l: &Limits,
    out: &mut Output,
    w: &mut Vec<String>,
    embeds: &mut crate::embedding::Objects<'_>,
) -> Result<(), Error> {
    let links = rels(pkg, main, w)?;
    let (slides, size) = slide_list(xml, l)?;
    for (n, id) in slides.iter().enumerate() {
        let slide_start = out.text.len();
        let mut shown = true;
        out.page(n + 1);
        let Some(rel) = links
            .iter()
            .find(|r| r.id == *id && r.kind.ends_with("/slide"))
        else {
            w.push(format!("slide {}: missing slide relationship {id}", n + 1));
            continue;
        };
        let mut objects = Vec::new();
        let slide_links = rels(pkg, &rel.target, w)?;
        let result = load(pkg, &rel.target).and_then(|xml| {
            readers::root(
                &xml,
                "sld",
                "http://schemas.openxmlformats.org/presentationml/2006/main",
                l,
            )?;
            if embeds.access.is_some() && xml.contains("oleObj") {
                objects = crate::ooxml_objects::presentation(&xml, l)?;
            }
            shown = slide_shown(&xml);
            if shown
                && let Some(size) = size
                && xml.contains("blip")
                && crate::slide_picture::listed(&xml, l, size, &slide_links)?
            {
                out.pictured_slides.push(n + 1);
            }
            readers::drawing_part(pkg, &rel.target, &xml, l, false, true, w, &objects)
        });
        if let Some(mut d) = optional(w, &rel.target, result)? {
            if let Some(size) = size {
                for s in std::mem::take(&mut d.shapes) {
                    if off_slide(&s, size) {
                        d.hidden.push((s.start, s.end, OFF_SLIDE));
                    }
                }
            }
            out.append(&d);
        } else {
            continue;
        }
        for object in objects {
            crate::ooxml_objects::object(pkg, &slide_links, object, out, l, embeds, None)?;
        }
        let mut seen = std::collections::HashSet::new();
        for suffix in ["/notesSlide", "/comments", "/comment"] {
            for r in &slide_links {
                if r.kind.ends_with(suffix) && seen.insert(r.target.clone()) {
                    let result = load(pkg, &r.target).and_then(|xml| {
                        if suffix == "/notesSlide" {
                            readers::drawing_part(pkg, &r.target, &xml, l, true, false, w, &[])
                        } else {
                            comments(&xml, l)
                        }
                    });
                    if let Some(d) = optional(w, &r.target, result)? {
                        // Speaker notes and comments are not part of the slide show.
                        let start = out.text.len();
                        out.append(&d);
                        out.hidden.push((start, out.text.len(), NOT_IN_VIEW));
                    }
                }
            }
        }
        if !shown {
            out.hidden.push((slide_start, out.text.len(), HIDDEN_SLIDE));
        }
    }
    Ok(())
}
/// Relationship identifiers in actual slide order, and the optional slide canvas in EMUs.
type SlideList = (Vec<String>, Option<(i64, i64)>);
pub(crate) fn slide_list(xml: &str, l: &Limits) -> Result<SlideList, Error> {
    let mut slides = Vec::new();
    let mut in_slides = false;
    let mut size = None;
    walk(xml, l, |e| {
        match e {
            Xml::Start("sldIdLst", _) => in_slides = true,
            Xml::End("sldIdLst") => in_slides = false,
            Xml::Start("sldId", e) if in_slides => slides.push(readers::rel_id(e)),
            Xml::Start("sldSz", e) => {
                let n = |k| attr(e, k).and_then(|v| v.parse::<i64>().ok());
                // Under an inch is no slide size (ECMA-376 Part 1, 19.7.12).
                size = n("cx")
                    .zip(n("cy"))
                    .filter(|(w, h)| *w >= 914_400 && *h >= 914_400);
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok((slides, size))
}
/// Whether a slide is shown in the slide show: not `show="0"` on the slide (ECMA-376 Part 1,
/// 19.3.1.38).
fn slide_shown(xml: &str) -> bool {
    let mut r = quick_xml::Reader::from_str(xml);
    loop {
        match r.read_event() {
            Ok(quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e)) => {
                return !matches!(attr(&e, "show").as_deref(), Some("0" | "false"));
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => return true,
            _ => {}
        }
    }
}
/// Whether a shape's text lies wholly outside the slide (`slide`: width and height), from the
/// file alone: a shape of its own frame, no placeholder, neither it nor a group turned, its
/// text wrapped and horizontal, and lying past an edge its text cannot flow back over (text
/// flows down from a top anchor and up from a bottom one).
fn off_slide(s: &SlideShape, slide: (i64, i64)) -> bool {
    // Planted: a turned shape is judged as if it stood straight.
    let turned = |x: &Xfrm| x.turned && !crate::hidden::plant("pptx-off-slide-turned");
    let Some(own) = s.xfrm.filter(|x| !turned(x)) else {
        return false;
    };
    if s.placeholder || s.groups.iter().any(turned) || s.wrap_none || s.vertical {
        return false;
    }
    let (Some((x, y)), Some((w, h))) = (own.off, own.ext) else {
        return false;
    };
    // Its left and right, top and bottom edges, through each group from the innermost out.
    let mut across = (x as f64, x as f64 + w as f64);
    let mut down = (y as f64, y as f64 + h as f64);
    for g in s.groups.iter().rev() {
        let (Some(off), Some(ext)) = (g.off, g.ext) else {
            return false;
        };
        let (inner, size) = (g.ch_off.unwrap_or(off), g.ch_ext.unwrap_or(ext));
        across = through(across, (inner.0, size.0), (off.0, ext.0), g.flip_h);
        down = through(down, (inner.1, size.1), (off.1, ext.1), g.flip_v);
    }
    let (left, right) = (across.0.min(across.1), across.0.max(across.1));
    let (top, bottom) = (down.0.min(down.1), down.0.max(down.1));
    let anchor = s.anchor.as_deref().unwrap_or("t");
    right <= 0.0
        || left >= slide.0 as f64
        || (top >= slide.1 as f64 && anchor == "t")
        || (bottom <= 0.0 && anchor == "b")
}
/// Two edges along one axis in a group's child space (its start and size) as they lie in the
/// group's own box, mirrored when the group is flipped along it.
fn through(edges: (f64, f64), inner: (i64, i64), outer: (i64, i64), flip: bool) -> (f64, f64) {
    let scale = if inner.1 == 0 {
        1.0
    } else {
        outer.1 as f64 / inner.1 as f64
    };
    let at = |v: f64| {
        let v = (v - inner.0 as f64) * scale;
        outer.0 as f64 + if flip { outer.1 as f64 - v } else { v }
    };
    (at(edges.0), at(edges.1))
}
/// An XML boolean attribute that is set (`1` or `true`).
fn flag(e: &quick_xml::events::BytesStart<'_>, k: &str) -> bool {
    matches!(attr(e, k).as_deref(), Some("1" | "true"))
}
pub(crate) fn drawing(
    xml: &str,
    l: &Limits,
    notes: bool,
    slide: bool,
    suppress_previews: bool,
    charts: &mut Vec<String>,
    load: &mut impl FnMut(crate::story::Embed, &str) -> Result<Option<String>, Error>,
) -> Result<Output, Error> {
    let mut out = Output::new(l.max_chars);
    let mut para = String::new();
    let mut in_para = false;
    let mut in_text = false;
    let mut title = false;
    let mut skip = false;
    let mut table = false;
    let mut row = Vec::new();
    let mut cell = Vec::new();
    let mut in_object = false;
    // Slides only: each shape's text and transform, and its groups'.
    struct Open {
        group: bool,
        shape: SlideShape,
        xfrm_done: bool,
        /// `cNvPr hidden="1"`: the shape, or the group with all it holds, is not drawn.
        hidden: bool,
        named: bool,
    }
    let track = !notes;
    let mut open: Vec<Open> = Vec::new();
    let mut xfrm: Option<Xfrm> = None;
    let num = |e: &quick_xml::events::BytesStart<'_>, k: &str| {
        attr(e, k).and_then(|v| v.parse::<i64>().ok())
    };
    let pair = |e: &quick_xml::events::BytesStart<'_>, a: &str, b: &str| num(e, a).zip(num(e, b));
    walk(xml, l, |e| {
        if track {
            match &e {
                Xml::Start(name @ ("sp" | "graphicFrame" | "pic" | "cxnSp" | "grpSp"), _) => {
                    let groups = open
                        .iter()
                        .filter(|o| o.group)
                        .filter_map(|o| o.shape.xfrm)
                        .collect();
                    open.push(Open {
                        group: *name == "grpSp",
                        shape: SlideShape {
                            start: out.text.len(),
                            groups,
                            ..Default::default()
                        },
                        xfrm_done: false,
                        hidden: false,
                        named: false,
                    });
                }
                Xml::Start("cNvPr", x) => {
                    if let Some(o) = open.last_mut().filter(|o| !o.named) {
                        o.named = true;
                        o.hidden = flag(x, "hidden");
                    }
                }
                Xml::Start("bodyPr", x) => {
                    if let Some(o) = open.last_mut().filter(|o| !o.group) {
                        o.shape.wrap_none = attr(x, "wrap").as_deref() == Some("none");
                        o.shape.vertical = attr(x, "vert").is_some_and(|v| v != "horz");
                        o.shape.anchor = attr(x, "anchor");
                    }
                }
                Xml::Start("xfrm", x) if open.last().is_some_and(|o| !o.xfrm_done) => {
                    xfrm = Some(Xfrm {
                        turned: num(x, "rot").unwrap_or(0) != 0,
                        flip_h: flag(x, "flipH"),
                        flip_v: flag(x, "flipV"),
                        ..Default::default()
                    });
                }
                Xml::Start(name @ ("off" | "ext" | "chOff" | "chExt"), x) if xfrm.is_some() => {
                    let v = match *name {
                        "off" | "chOff" => pair(x, "x", "y"),
                        _ => pair(x, "cx", "cy"),
                    };
                    if let Some(t) = xfrm.as_mut() {
                        match *name {
                            "off" => t.off = v,
                            "ext" => t.ext = v,
                            "chOff" => t.ch_off = v,
                            _ => t.ch_ext = v,
                        }
                    }
                }
                Xml::End("xfrm") => {
                    if let (Some(t), Some(o)) = (xfrm.take(), open.last_mut()) {
                        o.shape.xfrm = Some(t);
                        o.xfrm_done = true;
                    }
                }
                Xml::Start("ph", _) => {
                    if let Some(o) = open.last_mut().filter(|o| !o.group) {
                        o.shape.placeholder = true;
                    }
                }
                _ => {}
            }
        }
        let closes = track
            && matches!(
                e,
                Xml::End("sp" | "graphicFrame" | "pic" | "cxnSp" | "grpSp")
            );
        let result = (|| -> Result<(), Error> {
            match e {
                Xml::Start("oleObj", _) if suppress_previews => in_object = true,
                Xml::End("oleObj") => in_object = false,
                Xml::Start("chart", e) => charts.push(readers::rel_id(e)),
                Xml::Start("relIds" | "blip", e) if !in_object => {
                    let (kind, key) = if e.local_name().as_ref() == "relIds" {
                        (crate::story::Embed::Diagram, "dm")
                    } else {
                        (crate::story::Embed::Picture, "embed")
                    };
                    if let Some(id) = attr(e, key)
                        && let Some(text) = load(kind, &id)?
                    {
                        if table {
                            cell.push(text);
                        } else {
                            out.line(&text, false);
                        }
                    }
                }
                Xml::Start("sp", _) => {
                    title = false;
                    skip = false;
                }
                Xml::Start("ph", e) => {
                    let kind = attr(e, "type").unwrap_or_default();
                    title = kind == "title" || kind == "ctrTitle";
                    skip = notes && kind == "sldNum";
                }
                Xml::Start("tbl", _) => table = true,
                Xml::End("tbl") => table = false,
                Xml::Start("tr", _) if table => row.clear(),
                Xml::Start("tc", _) if table => cell.clear(),
                Xml::End("tc") if table => row.push(cell.join("\n")),
                Xml::End("tr") if table => out.line(&row.join("\t"), false),
                Xml::Start("p", _) => {
                    para.clear();
                    in_para = true;
                }
                Xml::Start("t", _) if in_para => in_text = true,
                Xml::End("t") => in_text = false,
                Xml::Start("br", _) if in_para => para.push('\n'),
                Xml::Start("tab", _) if in_para => para.push('\t'),
                Xml::Text(s) if in_text => para.push_str(s),
                Xml::End("p") => {
                    if !skip {
                        if table {
                            cell.push(para.clone());
                        } else {
                            out.line(&para, title);
                        }
                    }
                    in_para = false;
                }
                Xml::End("sp") => {
                    skip = false;
                    title = false;
                }
                _ => {}
            }
            Ok(())
        })();
        if closes && let Some(mut o) = open.pop() {
            o.shape.end = out.text.trim_end_matches('\n').len();
            let SlideShape { start, end, .. } = o.shape;
            // Planted: a hidden group does not hide what it holds.
            let ignored = o.group && crate::hidden::plant("pptx-group-hidden-ignored");
            if slide && o.hidden && !ignored && end > start {
                out.hidden.push((start, end, HIDDEN_SHAPE));
            }
            if !o.group && end > start {
                out.shapes.push(o.shape);
            }
        }
        result
    })?;
    Ok(out)
}
fn comments(xml: &str, l: &Limits) -> Result<Output, Error> {
    let mut out = Output::new(l.max_chars);
    let mut text = String::new();
    let mut capture = false;
    let mut paragraph = false;
    walk(xml, l, |e| {
        match e {
            Xml::Start("p", _) => {
                paragraph = true;
                text.clear();
            }
            Xml::Start("text" | "t", _) => {
                capture = true;
                if !paragraph {
                    text.clear();
                }
            }
            Xml::Start("br", _) if paragraph => text.push('\n'),
            Xml::Start("tab", _) if paragraph => text.push('\t'),
            Xml::Text(s) if capture => text.push_str(s),
            Xml::End("text" | "t") => {
                capture = false;
                if !paragraph {
                    out.line(&text, false);
                }
            }
            Xml::End("p") => {
                paragraph = false;
                out.line(&text, false);
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(out)
}
