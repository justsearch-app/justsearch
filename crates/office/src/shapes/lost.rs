//! What stands on a slide and is not drawn: its place, of what kind it is, and the words the file
//! has for it.
use super::tree::Node;
use crate::hidden::plant;
use serde_json::{Value, json};

/// Lines of one such thing, and letters of one line.
const LINES: usize = 200;
const LONG: usize = 300;

/// `kind` is one of chart, diagram, picture and object.
pub(super) fn missing(kind: &str, lines: Vec<String>, letters: &mut usize) -> Value {
    let mut words = Vec::new();
    for line in lines.into_iter().take(LINES) {
        let line: String = line
            .chars()
            .filter(|c| !c.is_control())
            .take(LONG.min(*letters))
            .collect();
        *letters -= line.chars().count();
        if !line.trim().is_empty() {
            words.push(line.trim().to_owned());
        }
    }
    json!({"kind": kind, "words": words})
}

fn below<'a>(n: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for k in &n.kids {
        if *k.name == *name {
            out.push(k);
        } else {
            below(k, name, out);
        }
    }
}
fn every<'a>(n: &'a Node, name: &str) -> Vec<&'a Node> {
    let mut out = Vec::new();
    below(n, name, &mut out);
    out
}
/// The paragraphs below an element.
fn lines(n: &Node) -> Vec<String> {
    every(n, "p")
        .into_iter()
        .map(super::words::letters)
        .collect()
}

/// Title, axes, series and groups of a chart as they were when it was saved.
pub(super) fn chart(tree: &Node) -> Vec<String> {
    let mut all: Vec<String> = every(tree, "title").into_iter().flat_map(lines).collect();
    let saved =
        |n: &Node| -> Vec<String> { every(n, "v").into_iter().map(|v| v.text.clone()).collect() };
    let series = every(tree, "ser");
    for s in &series {
        all.extend(s.kid("tx").map(saved).unwrap_or_default());
    }
    all.extend(
        series
            .first()
            .and_then(|s| s.kid("cat"))
            .map(saved)
            .unwrap_or_default(),
    );
    if plant("slides-chart-wordless") {
        all.clear();
    }
    all
}
/// The entries of a diagram.
pub(super) fn diagram(tree: &Node) -> Vec<String> {
    every(tree, "pt").into_iter().flat_map(lines).collect()
}
