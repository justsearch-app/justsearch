//! Saved, visible notebook sources. Never runs code or reads outputs.
use jsr_office::form;
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{fmt, time::Instant};

#[derive(Deserialize)]
struct Notebook<'a> {
    nbformat: u16,
    #[serde(borrow)]
    cells: Option<Cells<'a>>,
    #[serde(borrow)]
    worksheets: Option<Worksheets<'a>>,
}
#[derive(Deserialize)]
struct Cells<'a>(#[serde(borrow, deserialize_with = "cells")] Vec<Cell<'a>>);
#[derive(Deserialize)]
struct Worksheet<'a> {
    #[serde(borrow)]
    cells: Cells<'a>,
}
#[derive(Deserialize)]
struct Cell<'a> {
    #[serde(borrow)]
    input: Option<&'a RawValue>,
    #[serde(default, borrow)]
    source: Option<&'a RawValue>,
    #[serde(default)]
    metadata: Meta,
}
#[derive(Deserialize, Default)]
struct Meta {
    #[serde(default)]
    jupyter: Display,
}
#[derive(Deserialize, Default)]
struct Display {
    #[serde(default)]
    source_hidden: bool,
}

// Older notebooks group cells by worksheet. Flatten as we parse so the
// existing cell bound applies to the whole file, not to each sheet.
#[derive(Deserialize)]
struct Worksheets<'a>(#[serde(borrow, deserialize_with = "worksheets")] Vec<Cell<'a>>);
fn worksheets<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Cell<'de>>, D::Error> {
    d.deserialize_seq(Rows::Worksheets)
}

fn cells<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Cell<'de>>, D::Error> {
    d.deserialize_seq(Rows::Cells)
}

enum Rows {
    Worksheets,
    Cells,
}
impl<'de> Visitor<'de> for Rows {
    type Value = Vec<Cell<'de>>;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of notebook cells or worksheets")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut rows = Vec::new();
        loop {
            match self {
                Rows::Cells => match seq.next_element()? {
                    Some(cell) => rows.push(cell),
                    None => break,
                },
                Rows::Worksheets => match seq.next_element::<Worksheet>()? {
                    Some(sheet) => rows.extend(sheet.cells.0),
                    None => break,
                },
            }
            if rows.len() > 100_000 {
                return Err(A::Error::custom("over 100000 notebook cells"));
            }
        }
        Ok(rows)
    }
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Source {
    Line(String),
    Lines(Vec<String>),
}

// Bare data has no URI header. Restrict the guess to whole, very long
// metadata tokens with base64 grouping, alphabet and punctuation. Never
// scan code for bare runs, or take a substring out of a URL.
fn bare_payload(s: &str) -> bool {
    if s.len() < 1024 || !s.len().is_multiple_of(4) {
        return false;
    }
    let body = s.trim_end_matches('=');
    s.len() - body.len() <= 2
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        && s.contains(['+', '/', '='])
        && body.bytes().any(|b| b.is_ascii_digit())
        && body.bytes().any(|b| b.is_ascii_uppercase())
        && body.bytes().any(|b| b.is_ascii_lowercase())
}

// Omit inline data before charging the character limit. Keep Markdown
// delimiters, link targets, alt text and any prose on either side.
fn append(text: &mut String, remaining: &mut usize, s: &str, metadata: bool) {
    let mut separate = !text.is_empty() && !text.ends_with('\n');
    let mut emit = |part: &str| {
        if separate && !part.is_empty() && *remaining > 0 {
            text.push('\n');
            *remaining -= 1;
            separate = false;
        }
        for c in part.chars().take(*remaining) {
            text.push(c);
            *remaining -= 1;
        }
        *remaining == 0
    };
    for piece in s.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let mut start = 0;
        if metadata && bare_payload(word) {
            start = word.len();
        } else {
            for (i, _) in word.match_indices(['d', 'D']) {
                if i < start || i > 0 && !word[..i].ends_with(['(', '<', '"', '\'', '[']) {
                    continue;
                }
                if let Some(header) = crate::data_header(&word[i..]) {
                    if emit(&word[start..i]) {
                        return;
                    }
                    let payload = &word[i + header.len()..];
                    let end = payload
                        .find([')', ']', '>', '"', '\''])
                        .unwrap_or(payload.len());
                    start = i + header.len() + end;
                }
            }
        }
        if emit(&piece[start..]) {
            break;
        }
    }
}

/// A notebook as somebody reads it, cell after cell: its notes laid out, its code as code. Only for
/// looking at. Nothing when it is none.
pub(crate) fn shown(bytes: &[u8], limits: &jsr_office::Limits) -> Option<form::Form> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let doc: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let sheets = doc["worksheets"].as_array();
    let older = sheets.into_iter().flatten().map(|sheet| &sheet["cells"]);
    let cells = std::iter::once(&doc["cells"]).chain(older);
    let mut all = form::Gathering::default();
    for cell in cells.filter_map(|c| c.as_array()).flatten() {
        if cell["metadata"]["jupyter"]["source_hidden"] == true {
            continue;
        }
        let own = Some(&cell["source"]).filter(|s| !s.is_null());
        let text = match own.unwrap_or(&cell["input"]) {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Array(lines) => lines.iter().filter_map(|l| l.as_str()).collect(),
            _ => continue,
        };
        if text.trim().is_empty() {
            continue;
        }
        // Older ones keep a heading as a cell of its own.
        let more = all.add(match (cell["cell_type"].as_str(), cell["level"].as_u64()) {
            (Some("code"), _) => form::plain(&text, true, None),
            (Some("heading"), level) => {
                let signs = "#".repeat(level.unwrap_or(1).clamp(1, 6) as usize);
                form::markdown(&format!("{signs} {}", text.replace('\n', " ")), limits)
            }
            (Some("markdown"), _) if !crate::plant("notebook-notes-with-signs") => {
                form::markdown(&text, limits)
            }
            _ => form::plain(&text, false, None),
        });
        if !more {
            break;
        }
    }
    (!all.form.blocks.is_empty()).then_some(all.form)
}

pub(crate) fn read(
    bytes: &[u8],
    max: usize,
    end: Instant,
) -> Result<(String, Vec<String>), String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let doc: Notebook = serde_json::from_slice(bytes)
        .map_err(|e| format!("cannot read notebook structure: {e}"))?;
    let cells = match doc.nbformat {
        4 => doc.cells.ok_or("notebook lacks cells")?.0,
        2 | 3 => {
            doc.worksheets
                .filter(|w| !w.0.is_empty())
                .ok_or("no worksheet cells")?
                .0
        }
        n => return Err(format!("notebook version {n} is not read")),
    };
    let mut remaining = max.saturating_add(1);
    let mut text = String::new();
    let mut hidden = false;
    let mut omitted = false;
    for cell in cells {
        if Instant::now() >= end {
            return Err("time limit reached".into());
        }
        // A cell type selects a renderer, not whether its author wrote
        // text. Older code cells called their source "input".
        let source = cell.source.or(cell.input);
        if cell.metadata.jupyter.source_hidden {
            hidden = true;
            continue;
        }
        let Some(raw) = source else {
            omitted = true;
            continue;
        };
        let Ok(source) = serde_json::from_str::<Source>(raw.get()) else {
            omitted = true;
            continue;
        };
        // A URI can span arbitrary JSON fragments of a single source.
        let source = match source {
            Source::Line(s) => s,
            Source::Lines(v) => v.into_iter().collect(),
        };
        append(&mut text, &mut remaining, &source, false);
        if remaining == 0 {
            break;
        }
    }
    // Give the source priority under the character budget. Walk additional
    // strings in place, without building a tree of arbitrary metadata.
    let mut notes = Vec::new();
    if remaining > 0 {
        let mut extra = Annotations {
            text: &mut text,
            remaining,
            end,
            scope: Scope::Notebook,
        };
        if extra
            .deserialize(&mut serde_json::Deserializer::from_slice(bytes))
            .is_err()
        {
            if Instant::now() >= end {
                return Err("time limit reached".into());
            }
            notes.push("Some notebook annotations could not be read.".to_owned());
        }
    }
    if hidden {
        notes.push("Explicitly hidden notebook cell source was not read.".to_owned());
    }
    if omitted {
        notes.push("A notebook cell lacked a recognized text source.".to_owned());
    }
    Ok((text, notes))
}

// File, worksheet and cell metadata can all contain author names, tags
// and notes. Skip program state, payloads and the separately read sources
// (including hidden ones). Never treat JSON keys as written content.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Notebook,
    Worksheet,
    Cell,
    Metadata,
    Other,
}

struct Annotations<'a> {
    text: &'a mut String,
    remaining: usize,
    end: Instant,
    scope: Scope,
}
impl<'de> DeserializeSeed<'de> for &mut Annotations<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        if Instant::now() >= self.end {
            return Err(D::Error::custom("time limit reached"));
        }
        if self.remaining == 0 {
            IgnoredAny::deserialize(d).map(|_| ())
        } else {
            d.deserialize_any(self)
        }
    }
}
impl<'de> Visitor<'de> for &mut Annotations<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a notebook value")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            // Inside an annotation, "source" can be an attribution.
            let cell_field = self.scope != Scope::Metadata
                && matches!(key.as_str(), "source" | "input" | "cell_type" | "id");
            if cell_field
                || self.scope == Scope::Cell && matches!(key.as_str(), "outputs" | "attachments")
                || matches!(
                    key.as_str(),
                    "execution_count"
                        | "prompt_number"
                        | "execution"
                        | "widgets"
                        | "kernelspec"
                        | "language_info"
                        | "signature"
                        | "base64"
                )
                || key.starts_with("image/")
            {
                map.next_value::<IgnoredAny>()?;
            } else {
                let parent = self.scope;
                self.scope = match (parent, key.as_str()) {
                    (Scope::Metadata, _) | (_, "metadata") => Scope::Metadata,
                    (Scope::Notebook, "worksheets") => Scope::Worksheet,
                    (Scope::Notebook | Scope::Worksheet, "cells") => Scope::Cell,
                    _ => Scope::Other,
                };
                map.next_value_seed(&mut *self)?;
                self.scope = parent;
            }
        }
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(&mut *self)?.is_some() {}
        Ok(())
    }
    fn visit_str<E>(self, s: &str) -> Result<(), E> {
        append(
            self.text,
            &mut self.remaining,
            s,
            self.scope == Scope::Metadata,
        );
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, n: i64) -> Result<(), E> {
        self.number(n);
        Ok(())
    }
    fn visit_u64<E>(self, n: u64) -> Result<(), E> {
        self.number(n);
        Ok(())
    }
    fn visit_f64<E>(self, n: f64) -> Result<(), E> {
        self.number(n);
        Ok(())
    }
}

impl Annotations<'_> {
    fn number(&mut self, n: impl fmt::Display) {
        if self.scope == Scope::Metadata {
            append(self.text, &mut self.remaining, &n.to_string(), false);
        }
    }
}

#[cfg(test)]
mod shown_tests {
    use jsr_office::form::Shape;

    #[test]
    fn a_notebook_shows_its_notes_laid_out_and_its_code_as_code() {
        let file = br##"{"nbformat":4,"cells":[
            {"cell_type":"markdown","source":["# Tides\n","**High** water"]},
            {"cell_type":"code","source":"x = 1  # **no**","outputs":[{"text":"secret"}]},
            {"cell_type":"code","source":"gone","metadata":{"jupyter":{"source_hidden":true}}}]}"##;
        let form = super::shown(file, &jsr_office::Limits::default()).unwrap();
        let all: Vec<_> = form
            .blocks
            .iter()
            .map(|b| {
                (
                    &b.shape,
                    b.spans.iter().map(|s| s.text.as_str()).collect::<String>(),
                )
            })
            .collect();
        assert_eq!(all.len(), 3, "{all:?}");
        assert_eq!((all[0].0, all[0].1.as_str()), (&Shape::Heading(1), "Tides"));
        assert_eq!(
            (all[1].0, all[1].1.as_str()),
            (&Shape::Paragraph, "High water")
        );
        assert_eq!(
            (all[2].0, all[2].1.as_str()),
            (&Shape::Code, "x = 1  # **no**")
        );
        let old = br#"{"nbformat":3,"worksheets":[{"cells":[{"cell_type":"heading","level":2,"source":"Old"},{"cell_type":"code","input":"y"}]}]}"#;
        assert_eq!(
            super::shown(old, &jsr_office::Limits::default())
                .unwrap()
                .blocks
                .len(),
            2
        );
        assert!(super::shown(b"{}", &jsr_office::Limits::default()).is_none());
    }
}
