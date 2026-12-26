//! Only saved presentation properties which establish absence from the ordinary
//! sheet. This does not change text, recognition, addresses, or query matching.
use super::{COLUMNS, Node, Tree, count};
use std::collections::HashMap;

/// Keep a bounded prefix of optional metadata (at most about 6 MiB of triples)
/// without ever shortening the actual sheet. Adjacent cells with the same
/// reason coalesce before they count against that limit.
pub(super) fn add(spans: &mut crate::hidden::Spans, start: usize, end: usize, why: u16) {
    if start >= end || why == 0 {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.1 == start
        && last.2 == why
    {
        last.1 = end;
        return;
    }
    if spans.len() < jsr_record::MAX_EVIDENCE_BYTES / 64 {
        spans.push((start, end, why));
    }
}

/// Inclusive runs of explicitly collapsed columns, in sheet order. An invalid
/// repetition makes every later position uncertain, not the earlier positions.
pub(super) fn columns(t: &Tree, sheet: &Node) -> Vec<(u64, u64)> {
    let mut at = 0u64;
    let mut ranges = Vec::new();
    let mut stack: Vec<_> = sheet.children.iter().rev().copied().collect();
    let mut rows_seen = false;
    while let Some(i) = stack.pop() {
        let n = &t.nodes[i];
        match n.name.as_str() {
            "table:table-column" => {
                if rows_seen {
                    return Vec::new();
                }
                let Some(width) = n
                    .attr("table:number-columns-repeated")
                    .map_or(Some(1), count)
                else {
                    break;
                };
                let end = at.saturating_add(width).min(COLUMNS);
                if n.attr("table:visibility") == Some("collapse") && at < end {
                    ranges.push((at + 1, end));
                }
                at = end;
                if at == COLUMNS {
                    break;
                }
            }
            "table:table-header-columns" | "table:table-columns" | "table:table-column-group" => {
                stack.extend(n.children.iter().rev().copied());
            }
            "table:table-row"
            | "table:table-header-rows"
            | "table:table-rows"
            | "table:table-row-group" => rows_seen = true,
            _ => {}
        }
    }
    ranges
}
pub(super) fn collapsed_at(ranges: &[(u64, u64)], col: u64) -> bool {
    ranges
        .get(ranges.partition_point(|&(_, end)| end < col))
        .is_some_and(|&(start, _)| start <= col)
}
pub(super) fn single(n: &Node, attr: &str) -> bool {
    n.attr(attr).map_or(Some(1), count) == Some(1)
}

/// Resolve only direct, unambiguous table properties. A visible sibling is
/// required and the first sheet is never hidden on our say-so. Embedded
/// documents have their own styles, not those of their host.
pub(super) fn sheets<'a>(
    content: &'a Tree,
    document: usize,
    styles: Option<&'a Tree>,
    ids: &[usize],
) -> Vec<bool> {
    let mut defs: HashMap<&str, Option<bool>> = HashMap::new();
    if content.bound.is_some() || styles.is_some_and(|t| t.bound.is_some()) {
        return Vec::new();
    }
    for (tree, root) in [(content, document)]
        .into_iter()
        .chain(styles.map(|t| (t, 0)))
    {
        for &g in &tree.nodes[root].children {
            if !matches!(
                tree.nodes[g].name.as_str(),
                "office:automatic-styles" | "office:styles"
            ) {
                continue;
            }
            for &i in &tree.nodes[g].children {
                let n = &tree.nodes[i];
                if n.name != "style:style" || n.attr("style:family") != Some("table") {
                    continue;
                }
                let Some(name) = n.attr("style:name").filter(|n| !n.is_empty()) else {
                    continue;
                };
                let mut prop = n
                    .children
                    .iter()
                    .map(|&j| &tree.nodes[j])
                    .filter(|p| p.name == "style:table-properties");
                let shown = prop.next().and_then(|p| match p.attr("table:display") {
                    Some("true") => Some(true),
                    Some("false") => Some(false),
                    _ => None,
                });
                let single = if prop.next().is_none()
                    && n.attr("style:parent-style-name").is_none()
                    && !n
                        .children
                        .iter()
                        .any(|&j| tree.nodes[j].name == "style:map")
                {
                    shown
                } else {
                    None
                };
                defs.entry(name).and_modify(|v| *v = None).or_insert(single);
            }
        }
    }
    let display = |&i: &usize| {
        content.nodes[i]
            .attr("table:style-name")
            .and_then(|n| defs.get(n))
            .copied()
            .flatten()
    };
    if !ids.iter().any(|i| display(i) == Some(true)) {
        return Vec::new();
    }
    ids.iter()
        .enumerate()
        .map(|(index, i)| index != 0 && display(i) == Some(false))
        .collect()
}

/// A saved workbook view may select a tab despite its display property.
/// Unknown, damaged or large settings do not turn a guess into evidence.
pub(super) fn unselected(tree: &Tree, document: usize) -> bool {
    if tree.bound.is_some() {
        return false;
    }
    let mut groups = tree.nodes[document]
        .children
        .iter()
        .copied()
        .filter(|&j| tree.nodes[j].name == "office:settings");
    let Some(settings) = groups.next() else {
        return tree.nodes[document].name != "office:document-settings";
    };
    if groups.next().is_some() {
        return false;
    }
    let mut todo = vec![settings];
    while let Some(i) = todo.pop() {
        let n = &tree.nodes[i];
        if matches!(
            n.attr("config:name"),
            Some(
                "Views"
                    | "ActiveTable"
                    | "ActiveSheet"
                    | "CurrentTable"
                    | "CurrentSheet"
                    | "SelectedTable"
                    | "SelectedSheet"
            )
        ) {
            return false;
        }
        todo.extend(n.children.iter().copied());
    }
    true
}
