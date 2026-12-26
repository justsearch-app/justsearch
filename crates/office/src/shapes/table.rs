//! A table on a slide: its cells with what their table style gives them (ECMA-376 Part 1, 21.1.3).
use super::given;
use super::layer::Layer;
use super::paint::{Color, Fill, told};
use super::tree::Node;
use super::words::{self, Styles, rounded};
use crate::hidden::plant;
use serde_json::{Value, json};

const ROWS: usize = 500;
const COLUMNS: usize = 100;

pub(crate) fn table(table: &Node, layer: &Layer<'_>, letters: &mut usize) -> Value {
    let props = table.kid("tblPr");
    let on = |k| props.and_then(|p| p.on(k)).unwrap_or(false);
    let id = props
        .and_then(|p| p.kid("tableStyleId"))
        .map(|n| n.text.trim().to_owned());
    let given = id.as_deref().and_then(given::style);
    let style = layer.tables.and_then(|all| {
        // The file's usual style is for tables still to be made; one that names none has none.
        let id = id.as_deref()?;
        all.all("tblStyle").find(|s| s.a("styleId") == Some(id))
    });
    let style = style.or(given.as_ref().filter(|_| !plant("slides-table-unstyled")));
    let wide: Vec<_> = table
        .kid("tblGrid")
        .map_or(&[][..], |g| &g.kids)
        .iter()
        .filter(|c| &*c.name == "gridCol")
        .take(COLUMNS)
        .map(|c| rounded(c.pt("w").unwrap_or(0.0).clamp(0.0, 5000.0)))
        .collect();
    let all: Vec<_> = table.all("tr").take(ROWS).collect();
    let last = all.len().saturating_sub(1);
    let rows: Vec<_> = all
        .iter()
        .enumerate()
        .map(|(y, row)| {
            let cells: Vec<_> = row.all("tc").take(COLUMNS).collect();
            let end = cells.len().saturating_sub(1);
            let made: Vec<_> = cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.on("hMerge") != Some(true) && c.on("vMerge") != Some(true))
                .map(|(x, cell)| {
                    // Nearest first: what makes a cell special, then its band, then the whole.
                    let mut parts = Vec::new();
                    let first = on("firstRow") && y == 0;
                    if first {
                        parts.push("firstRow");
                    }
                    if on("lastRow") && y == last {
                        parts.push("lastRow");
                    }
                    if on("firstCol") && x == 0 {
                        parts.push("firstCol");
                    }
                    if on("lastCol") && x == end {
                        parts.push("lastCol");
                    }
                    if on("bandRow") && !first {
                        let n = y - usize::from(on("firstRow"));
                        parts.push(if n % 2 == 0 { "band1H" } else { "band2H" });
                    }
                    if on("bandCol") {
                        let n = x.saturating_sub(usize::from(on("firstCol")));
                        parts.push(if n % 2 == 0 { "band1V" } else { "band2V" });
                    }
                    parts.push("wholeTbl");
                    let parts: Vec<_> = parts.iter().filter_map(|p| style?.kid(p)).collect();
                    self::cell(cell, &parts, (x, y), (end, last), layer, letters)
                })
                .collect();
            json!({"high": rounded(row.pt("h").unwrap_or(0.0).clamp(0.0, 5000.0)), "cells": made})
        })
        .collect();
    json!({"wide": wide, "rows": rows})
}

fn cell(
    cell: &Node,
    parts: &[&Node],
    (x, y): (usize, usize),
    (end, last): (usize, usize),
    layer: &Layer<'_>,
    letters: &mut usize,
) -> Value {
    let look = &layer.look;
    let props = cell.kid("tcPr");
    let fill = props.and_then(|p| look.fill(p, None)).or_else(|| {
        parts.iter().find_map(|p| {
            let s = p.kid("tcStyle")?;
            if let Some(f) = s.kid("fill") {
                return look.fill(f, None);
            }
            let named = s.kid("fillRef")?;
            look.filled(look.theme.fill(named.n("idx")?)?, look.color(named, None))
        })
    });
    let fill = match fill {
        Some(Fill::Color(c)) => told(c),
        Some(Fill::Blend(stops, ..)) => stops.first().map_or(Value::Null, |s| told(s.1)),
        _ => Value::Null,
    };
    let width = |k: &str| cell.n(k).unwrap_or(1.0).clamp(1.0, COLUMNS as f64) as usize;
    let (across, down) = (width("gridSpan"), width("rowSpan"));
    let line = |own: &str, outer: &str, inner: Option<&str>| -> Value {
        let from_style = || {
            parts.iter().find_map(|p| {
                let borders = p.at(&["tcStyle", "tcBdr"])?;
                let side = borders.kid(inner.unwrap_or(outer))?;
                side.kid("ln").or_else(|| side.kid("lnRef"))
            })
        };
        let Some(l) = props.and_then(|p| p.kid(own)).or_else(from_style) else {
            return Value::Null;
        };
        let (color, width): (Option<Color>, f64) = if &*l.name == "lnRef" {
            let own = look.color(l, None);
            let theme = l.n("idx").and_then(|n| look.theme.line(n));
            (own, theme.and_then(|t| t.pt("w")).unwrap_or(0.75))
        } else {
            let color = match look.fill(l, None) {
                Some(Fill::Color(c)) => Some(c),
                _ => None,
            };
            (color, l.pt("w").unwrap_or(1.0))
        };
        color.map_or(Value::Null, |c| {
            json!([rounded(width.clamp(0.0, 100.0)), told(c)])
        })
    };
    let lines = [
        line("lnL", "left", (x > 0).then_some("insideV")),
        line("lnT", "top", (y > 0).then_some("insideH")),
        line("lnR", "right", (x + across <= end).then_some("insideV")),
        line("lnB", "bottom", (y + down <= last).then_some("insideH")),
    ];
    let texts: Vec<_> = parts.iter().filter_map(|p| p.kid("tcTxStyle")).collect();
    let named = |t: &&Node| {
        look.color(t, None)
            .or_else(|| look.color(t.kid("fontRef")?, None))
    };
    let body = cell.kid("txBody");
    let mut lists: Vec<&Node> = body.and_then(|b| b.kid("lstStyle")).into_iter().collect();
    let own = lists.len();
    lists.extend(layer.defaults);
    lists.extend(layer.styles.and_then(|s| s.kid("otherStyle")));
    let link = |id: &str| !id.is_empty();
    let styles = Styles {
        lists,
        own,
        color: texts.iter().find_map(named),
        bold: texts.iter().find_map(|t| t.on("b")),
        font: texts.iter().find_map(|t| {
            Some(match t.kid("fontRef")?.a("idx")? {
                "major" => "+mj-lt".to_owned(),
                "minor" => "+mn-lt".to_owned(),
                _ => return None,
            })
        }),
        look,
        number: layer.number,
        links: &link,
    };
    let inset = |k: &str, usual: f64| {
        rounded(
            props
                .and_then(|p| p.pt(k))
                .unwrap_or(usual)
                .clamp(0.0, 1000.0),
        )
    };
    json!({
        "span": [across, down],
        "fill": fill,
        "lines": lines,
        "inset": [inset("marL", 7.2), inset("marT", 3.6), inset("marR", 7.2), inset("marB", 3.6)],
        "anchor": match props.and_then(|p| p.a("anchor")) { Some("ctr") => "middle", Some("b") => "bottom", _ => "top" },
        "turn": match props.and_then(|p| p.a("vert")) { Some("vert") => 90, Some("vert270") => 270, _ => 0 },
        "paragraphs": body.map_or_else(Vec::new, |b| words::paragraphs(b, &styles, letters)),
    })
}
