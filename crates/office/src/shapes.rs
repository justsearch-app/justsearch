//! Shapes, pictures, charts and tables as every Office file tells them (ECMA-376 Part 1, 20 and 21),
//! with their places, outlines, colours and text. Slides, pages of Word files and sheets are made
//! of them. Nothing here draws; what leaves is numbers, colours, words and the numbers of pictures.
pub(crate) mod chart;
mod given;
mod graphic;
mod ground;
pub(crate) mod layer;
mod lost;
mod outline;
pub(crate) mod paint;
mod picture;
pub(crate) mod place;
pub(crate) mod placeholder;
pub(crate) mod store;
mod table;
pub(crate) mod tree;
pub(crate) mod words;

use serde_json::Value;
pub(crate) use words::{font_name, known_signs, rounded, sign_font};

/// Letters of one slide.
pub(crate) const LETTERS: usize = 200_000;
/// Numbers of all drawings on one slide, and of those kept for the next one.
pub(crate) const STROKES: usize = 400_000;

/// One paragraph of a note, as far as there is room for it.
pub(crate) fn told(text: &str, left: &mut usize, all: &mut Vec<String>) {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .take(*left)
        .collect();
    *left -= text.chars().count();
    if !text.trim().is_empty() {
        all.push(text.trim().into());
    }
}

/// The words of a slide in the order they stand in it, as the view finds them, then its notes.
pub fn said(slide: &Value) -> String {
    fn lines(out: &mut String, all: &Value) {
        for line in all.as_array().into_iter().flatten() {
            out.push_str(line.as_str().unwrap_or_default());
            out.push('\n');
        }
    }
    let mut out = String::new();
    let add = |out: &mut String, paragraphs: &Value| {
        for p in paragraphs.as_array().into_iter().flatten() {
            for r in p["runs"].as_array().into_iter().flatten() {
                out.push_str(r["t"].as_str().unwrap_or_default());
            }
            out.push('\n');
        }
    };
    for item in slide["items"].as_array().into_iter().flatten() {
        for part in item["drawing"]["parts"].as_array().into_iter().flatten() {
            if let Some(text) = part["t"].as_str() {
                out.push_str(text);
                out.push('\n');
            }
        }
        add(&mut out, &item["text"]["paragraphs"]);
        for row in item["table"]["rows"].as_array().into_iter().flatten() {
            for cell in row["cells"].as_array().into_iter().flatten() {
                add(&mut out, &cell["paragraphs"]);
            }
        }
        lines(&mut out, &item["missing"]["words"]);
    }
    lines(&mut out, &slide["words"]);
    lines(&mut out, &slide["notes"]);
    lines(&mut out, &slide["unseen"]);
    out
}
