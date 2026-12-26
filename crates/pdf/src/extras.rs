//! What a PDF carries besides page text: annotations and links, the outline, form fields, and
//! the names of attached files (listed, not read).

use std::collections::HashSet;

use crate::doc::Doc;
use crate::obj::{self, Obj};

/// Link targets and annotation text of a page (after its text, as the app's current reader does).
pub(crate) fn annotations(d: &Doc, page: &obj::Dict) -> Vec<String> {
    let mut out = Vec::new();
    let Some(obj::Obj::Array(a)) = page.get(b"Annots").map(|o| d.resolve(o)) else {
        return out;
    };
    if a.len() > 10_000 {
        d.cap("annotations per page (10000)");
    }
    for an in a.iter().take(10_000) {
        let Some(ad) = d.resolve(an).as_dict().cloned() else {
            continue;
        };
        match ad.name(b"Subtype").unwrap_or(b"") {
            b"Link" => {
                if let Some(act) = d.rdict(ad.get(b"A"))
                    && act.name(b"S") == Some(b"URI")
                    && let Some(u) = act
                        .get(b"URI")
                        .map(|o| d.resolve(o))
                        .and_then(|o| o.as_str().map(obj::text_string))
                {
                    let u = u.trim().to_string();
                    if !u.is_empty() {
                        out.push(u);
                    }
                }
            }
            b"Widget" | b"Popup" => {}
            _ => {
                if let Some(c) = ad
                    .get(b"Contents")
                    .map(|o| d.resolve(o))
                    .and_then(|o| o.as_str().map(obj::text_string))
                {
                    let c = c.trim().to_string();
                    if !c.is_empty() {
                        out.push(c);
                    }
                }
            }
        }
    }
    out
}

/// Outline (bookmark) titles in reading order.
pub(crate) fn outline_titles(d: &Doc) -> Vec<String> {
    let mut out = Vec::new();
    let Some(ol) = d.catalog().and_then(|c| d.rdict(c.get(b"Outlines"))) else {
        return out;
    };
    let mut seen = HashSet::new();
    let mut stack: Vec<obj::Obj> = ol.get(b"First").cloned().into_iter().collect();
    while let Some(node) = stack.pop() {
        if out.len() >= 20_000 {
            d.cap("outline titles (20000)");
            break;
        }
        if let obj::Obj::Ref(n, _) = node {
            if !seen.insert(n) {
                continue;
            }
        } else if seen.len() > 20_000 {
            d.cap("outline nodes (20001)");
            break;
        }
        let Some(it) = d.resolve(&node).as_dict().cloned() else {
            continue;
        };
        if let Some(t) = it
            .get(b"Title")
            .map(|o| d.resolve(o))
            .and_then(|o| o.as_str().map(obj::text_string))
        {
            let t: String = t.chars().filter(|c| !c.is_control()).collect();
            if !t.trim().is_empty() {
                out.push(t.trim().to_string());
            }
        }
        if let Some(n) = it.get(b"Next") {
            stack.push(n.clone());
        }
        if let Some(f) = it.get(b"First") {
            stack.push(f.clone());
        }
    }
    out
}

/// The first item of a paired choice is the value saved in the form, not its caption.
fn option_words(option: &Obj) -> Option<(&[u8], &[u8])> {
    match option {
        Obj::Str(word) => Some((word, word)),
        Obj::Array(pair) => {
            let [value, caption] = pair.as_slice() else {
                return None;
            };
            Some((value.as_str()?, caption.as_str()?))
        }
        _ => None,
    }
}

// Read only an explicit, ordinary single-choice widget. Never infer a selection
// from the first offered item or its default. Unknown, inherited, editable or
// multiple choices keep their literal saved value; field data is not page ink.
fn choice_caption(d: &Doc, field: &obj::Dict, budget: &mut usize) -> Option<String> {
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").ok().as_deref() == Some("pdf-choice-caption-dropped") {
        return None;
    }
    if field.name(b"FT") != Some(b"Ch")
        || field.name(b"Subtype") != Some(b"Widget")
        || field.get(b"Parent").is_some()
        || field.get(b"Kids").is_some()
    {
        return None;
    }
    let flags = match field.get(b"Ff") {
        None => 0,
        Some(Obj::Int(n)) if *n >= 0 => *n,
        _ => return None,
    };
    if flags & ((1 << 18) | (1 << 21)) != 0 {
        return None;
    }
    let stored = field.get(b"V")?.as_str()?;
    let options = field.get(b"Opt")?.as_array()?;
    let caption = match field.get(b"I") {
        Some(indices) => {
            let [Obj::Int(i)] = indices.as_array()? else {
                return None;
            };
            let (value, label) = option_words(options.get(usize::try_from(*i).ok()?)?)?;
            (value == stored).then_some(label)?
        }
        None => {
            // A saved index is optional. Only a complete, unambiguous comparison
            // proves the label without it; the work allowance is per document.
            *budget = budget.checked_sub(options.len())?;
            let mut found = None;
            for option in options {
                if d.over() {
                    return None;
                }
                let (value, label) = option_words(option)?;
                if value == stored && found.replace(label).is_some() {
                    return None;
                }
            }
            found?
        }
    };
    let text = obj::text_string(caption);
    (!text.trim().is_empty() && !text.chars().any(char::is_control)).then(|| text.trim().to_owned())
}

/// Interactive form fields with a value, as "name: value", and, when `with_captions`, the
/// captions of chosen options (only a top-level reading asks for them).
pub(crate) fn form_fields(d: &Doc, with_captions: bool) -> (Vec<String>, Vec<String>) {
    let mut out = Vec::new();
    let mut captions = Vec::new();
    let Some(af) = d.catalog().and_then(|c| d.rdict(c.get(b"AcroForm"))) else {
        return (out, captions);
    };
    let Some(obj::Obj::Array(fields)) = af.get(b"Fields").map(|o| d.resolve(o)) else {
        return (out, captions);
    };
    let mut seen = HashSet::new();
    let mut stack: Vec<obj::Obj> = fields.into_iter().rev().collect();
    let mut option_budget = 20_000usize;
    while let Some(f) = stack.pop() {
        if out.len() > 10_000 || seen.len() > 100_000 {
            d.cap(if out.len() > 10_000 {
                "form field values (10001)"
            } else {
                "form field nodes (100001)"
            });
            break;
        }
        if let obj::Obj::Ref(n, _) = f
            && !seen.insert(n)
        {
            continue;
        }
        let Some(fd) = d.resolve(&f).as_dict().cloned() else {
            continue;
        };
        let name = fd
            .get(b"T")
            .map(|o| d.resolve(o))
            .and_then(|o| o.as_str().map(obj::text_string))
            .unwrap_or_default();
        let value = match fd.get(b"V").map(|o| d.resolve(o)) {
            Some(obj::Obj::Str(s)) => obj::text_string(&s),
            Some(obj::Obj::Name(n)) if n != b"Off" => String::from_utf8_lossy(&n).to_string(),
            Some(obj::Obj::Array(a)) => a
                .iter()
                .filter_map(|x| d.resolve(x).as_str().map(obj::text_string))
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        };
        let value: String = value
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if !value.trim().is_empty() {
            let key = name.trim();
            let value = value.trim();
            out.push(format!("{key}: {value}"));
            if with_captions
                && key.chars().any(char::is_alphanumeric)
                && !key.chars().any(char::is_control)
                && let Some(label) = choice_caption(d, &fd, &mut option_budget)
                && label != value
            {
                // Repeat the authored key without inventing searchable words.
                captions.push(format!("↳ {key}: {label}"));
            }
        }
        if let Some(obj::Obj::Array(k)) = fd.get(b"Kids").map(|o| d.resolve(o)) {
            for kid in k.into_iter().rev() {
                // Widget-only kids carry no own name; they repeat the parent's value.
                if d.resolve(&kid)
                    .as_dict()
                    .is_some_and(|kd| kd.get(b"T").is_some())
                {
                    stack.push(kid);
                }
            }
        }
    }
    (out, captions)
}

/// Names of attached files: the EmbeddedFiles name tree and file attachment annotations.
/// Their content is not decoded.
pub(crate) fn attachment_names(d: &Doc, pages: &[obj::Dict]) -> Vec<String> {
    let mut specs: Vec<Obj> = Vec::new();
    if let Some(ef) = d
        .catalog()
        .and_then(|c| d.rdict(c.get(b"Names")))
        .and_then(|n| n.get(b"EmbeddedFiles").cloned())
    {
        let mut stack = vec![ef];
        let mut seen = HashSet::new();
        while let Some(node) = stack.pop() {
            if seen.len() > 10_000 {
                d.cap("attachment name tree nodes (10001)");
                break;
            }
            if let Obj::Ref(n, _) = node
                && !seen.insert(n)
            {
                continue;
            }
            let Some(nd) = d.resolve(&node).as_dict().cloned() else {
                continue;
            };
            if let Some(Obj::Array(k)) = nd.get(b"Kids").map(|o| d.resolve(o)) {
                stack.extend(k.into_iter().rev());
            }
            if let Some(Obj::Array(n)) = nd.get(b"Names").map(|o| d.resolve(o)) {
                for pair in n.chunks(2) {
                    if let [_, spec] = pair {
                        specs.push(spec.clone());
                    }
                }
            }
        }
    }
    for p in pages {
        if let Some(Obj::Array(a)) = p.get(b"Annots").map(|o| d.resolve(o)) {
            if a.len() > 10_000 {
                d.cap("annotations per page (10000)");
            }
            for an in a.iter().take(10_000) {
                if let Some(ad) = d.resolve(an).as_dict()
                    && ad.name(b"Subtype") == Some(b"FileAttachment")
                    && let Some(fs) = ad.get(b"FS")
                {
                    specs.push(fs.clone());
                }
            }
        }
    }
    let mut out = Vec::new();
    if specs.len() > 1000 {
        d.cap("attachment specifications (1000)");
    }
    for spec in specs.into_iter().take(1000) {
        let Some(sd) = d.resolve(&spec).as_dict().cloned() else {
            continue;
        };
        if d.rdict(sd.get(b"EF")).is_none() {
            continue;
        }
        let name = [&b"UF"[..], b"F"]
            .iter()
            .find_map(|k| {
                sd.get(k)
                    .map(|o| d.resolve(o))
                    .and_then(|o| o.as_str().map(obj::text_string))
            })
            .unwrap_or_else(|| "(unnamed)".to_string());
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}
