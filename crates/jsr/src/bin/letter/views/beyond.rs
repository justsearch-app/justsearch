//! What the search knows of a Word file and no sheet of it shows.
use super::found::Known;
use super::{More, Shown};
use crate::paper_wire::{self};
use jsr_office::form::{self, Form};
use serde_json::Value;
use std::collections::HashSet;

/// What stands in one piece of a document: its paragraphs, their lines, and its cells.
pub fn standing(blocks: &[Shown], all: &mut HashSet<String>) {
    let mut add = |spans: &[(String, u8)], number: Option<u32>| {
        let text: String = spans.iter().map(|s| s.0.as_str()).collect();
        for part in text.lines().chain([text.as_str()]) {
            all.insert(form::squeezed(part));
        }
        if let Some(n) = number {
            all.insert(form::squeezed(&format!("{n}{text}")));
        }
    };
    for (_, more, _, _, spans) in blocks {
        match more {
            Some(More::Table { rows, .. }) => {
                rows.iter().flatten().for_each(|cell| add(cell, None));
            }
            Some(More::Number(n)) => add(spans, Some(*n)),
            None => add(spans, None),
        }
    }
}

/// What else the search knows of it: the heads of its pages, to stand above; their feet, notes,
/// comments and words inside pictures, to stand below.
pub fn beyond(known: &Known, shown: &HashSet<String>) -> [Vec<Value>; 2] {
    if jsr_engine::plant("desktop-word-notes-lost") {
        return Default::default();
    }
    let block = |shape, spans| form::Block {
        shape,
        level: 0,
        quote: 0,
        spans,
    };
    let (above, below): (Vec<_>, Vec<_>) = form::left_out(shown, &known.text, &known.hidden)
        .into_iter()
        .partition(|left| left.above);
    let blocks = |left: Vec<form::Left>| -> Vec<_> {
        let shape = |hidden| {
            if hidden {
                form::Shape::Hidden
            } else {
                form::Shape::Paragraph
            }
        };
        left.into_iter()
            .map(|l| {
                block(
                    shape(l.hidden),
                    vec![form::Span {
                        text: l.text,
                        style: 0,
                    }],
                )
            })
            .collect()
    };
    let (mut above, mut below) = (blocks(above), blocks(below));
    if !above.is_empty() {
        above.push(block(form::Shape::Rule, Vec::new()));
    }
    if !below.is_empty() {
        below.insert(0, block(form::Shape::Rule, Vec::new()));
    }
    [above, below].map(|blocks| form::pieces(Form { blocks, cut: false }).0)
}

/// What the sheets of a Word file say, to be told from what else the search knows of it.
#[derive(Default)]
pub struct Seen {
    lines: HashSet<String>,
    /// Those with the number of a page in them, without their figures: the file says the numbers
    /// of its last printing.
    counted: HashSet<String>,
    /// All of it in one, as the search joins what stands in a box or along a chart.
    all: String,
}

impl Seen {
    /// Fewer letters than this stand in another word by chance.
    const LONG: usize = 12;
    /// Letters looked through for the lines that were not found as a whole.
    const LOOKED: usize = 1_000_000_000;

    pub fn add(&mut self, blocks: &[paper_wire::Block]) {
        paper_wire::said(blocks, &mut |told| {
            let text = form::squeezed(told.text);
            if told.counted {
                self.counted.insert(uncounted(&text));
            }
            self.lines.insert(text);
            if !told.again {
                self.all.extend(letters(told.text));
            }
        });
    }
    /// Notes in the margin, words the file hides, and whatever else no sheet shows.
    pub fn beside(&self, known: &Known) -> Vec<(String, bool)> {
        if jsr_engine::plant("desktop-paper-notes-lost") {
            return Vec::new();
        }
        let mut left = Self::LOOKED;
        let mut there = |part: &str| {
            let part: String = letters(part).collect();
            let bare = part.trim_start_matches(char::is_numeric);
            left = left.saturating_sub(self.all.len());
            self.lines.contains(&part)
                || bare.chars().nth(Self::LONG).is_some() && left > 0 && self.all.contains(bare)
        };
        form::left_out(&self.lines, &known.text, &known.hidden)
            .into_iter()
            .filter(|l| {
                // A figure alone is that of a page, or stands in a chart as it is written there.
                l.hidden
                    || l.text.contains(char::is_alphabetic)
                        && !self.counted.contains(&uncounted(&form::squeezed(&l.text)))
                        && !there(&l.text)
                        && !(l.text.contains(" = ") && l.text.split(" = ").all(&mut there))
            })
            .map(|l| (l.text, l.hidden))
            .collect()
    }
}

pub fn letters(text: &str) -> impl Iterator<Item = char> {
    let all = text.chars().filter(|c| c.is_alphanumeric());
    all.flat_map(char::to_lowercase)
}

pub fn uncounted(text: &str) -> String {
    text.chars().filter(|c| !c.is_numeric()).collect()
}
