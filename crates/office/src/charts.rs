//! Text from the displayed chart's own caches. Formulas and embedded workbooks are never read.
use crate::{
    Error, Limits, format,
    readers::{Output, Xml, walk},
};

fn bucket(path: &[String]) -> Option<usize> {
    let has = |s: &str| path.iter().any(|p| p == s);
    if has("title") {
        Some(usize::from(path.iter().any(|p| {
            matches!(p.as_str(), "catAx" | "valAx" | "dateAx" | "serAx")
        })))
    } else if has("ser") && has("tx") {
        Some(2)
    } else if has("strCache") || has("multiLvlStrCache") || has("strLit") {
        Some(3)
    } else if has("numCache") || has("numLit") {
        Some(4)
    } else {
        None
    }
}

pub(crate) fn read(xml: &str, l: &Limits) -> Result<Output, Error> {
    crate::readers::root(
        xml,
        "chartSpace",
        "http://schemas.openxmlformats.org/drawingml/2006/chart",
        l,
    )?;
    let mut groups: [Output; 5] = std::array::from_fn(|_| Output::new(l.max_chars));
    let mut path = Vec::new();
    let mut value = String::new();
    let mut paragraph = String::new();
    let mut capture = false;
    let mut code = String::from("General");
    let mut epoch = false;
    walk(xml, l, |e| {
        match e {
            Xml::Start(n, e) => {
                path.push(n.to_string());
                match n {
                    "date1904" => {
                        epoch = crate::xml::attr(e, "val").is_some_and(|s| s == "1" || s == "true")
                    }
                    "numCache" | "numLit" => code = "General".into(),
                    "p" => paragraph.clear(),
                    "v" | "t" | "formatCode" => {
                        value.clear();
                        capture = true;
                    }
                    "br" => paragraph.push('\n'),
                    "tab" => paragraph.push('\t'),
                    _ => {}
                }
            }
            Xml::Text(s) if capture => value.push_str(s),
            Xml::End(n) => {
                match n {
                    "formatCode" => {
                        capture = false;
                        if let Some(what) = format::limit(&value) {
                            return Err(Error::TooLarge(what));
                        }
                        code.clone_from(&value);
                    }
                    "t" => {
                        capture = false;
                        paragraph.push_str(&crate::xlsx::decode(&value));
                    }
                    "v" => {
                        capture = false;
                        if let Some(i) = bucket(&path)
                            && !groups[i].cut
                        {
                            let s = if i == 4 {
                                value
                                    .trim()
                                    .parse::<f64>()
                                    .ok()
                                    .map(|n| format::number(n, &code, epoch))
                                    .unwrap_or_default()
                            } else {
                                crate::xlsx::decode(&value)
                            };
                            groups[i].line(&s, false);
                        }
                    }
                    "p" => {
                        if let Some(i) = bucket(&path) {
                            groups[i].line(&paragraph, false);
                        }
                    }
                    _ => {}
                }
                path.pop();
            }
            _ => {}
        }
        Ok(())
    })?;
    let mut out = Output::new(l.max_chars);
    for group in groups {
        out.append(&group);
    }
    Ok(out)
}
