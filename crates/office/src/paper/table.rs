//! A table of a Word file: its columns, and each cell dressed by the style of the table, by the
//! part of the table it stands in and by what it says itself (ECMA-376 Part 1, 17.4 and 17.7.6).
use super::flow::{Around, Walk, gone, holder};
use super::look::{Edge, child, edge_told, long, on, shade, val, word};
use super::styles::{Dress, Edges, anchor, edges, margins, side};
use super::thing;
use crate::hidden::plant;
use crate::shapes::rounded;
use crate::shapes::tree::Node;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

const COLUMNS: usize = 200;
const ROWS: usize = 20_000;

/// Rows, or cells of a row, through whatever is put around them.
fn within<'n>(n: &'n Node, name: &str, out: &mut Vec<&'n Node>) {
    for k in &n.kids {
        if *k.name == *name {
            out.push(k);
        } else if holder(&k.name) || matches!(&*k.name, "sdt" | "AlternateContent" | "Choice") {
            within(k, name, out);
        }
    }
}

/// Which parts of the table its style may dress in a way of their own.
struct Parts {
    first_row: bool,
    last_row: bool,
    first_col: bool,
    last_col: bool,
    rows: bool,
    cols: bool,
}
impl Parts {
    fn read(props: Option<&Node>) -> Self {
        let look = props.and_then(|p| p.kid("tblLook"));
        let bits = look
            .and_then(|l| u32::from_str_radix(val(l)?, 16).ok())
            .unwrap_or(0);
        let set = |name: &str, bit: u32| {
            look.and_then(|l| word(l, name))
                .map_or(bits & bit != 0, |v| matches!(v, "1" | "true" | "on"))
        };
        Self {
            first_row: set("firstRow", 0x20),
            last_row: set("lastRow", 0x40),
            first_col: set("firstColumn", 0x80),
            last_col: set("lastColumn", 0x100),
            rows: !set("noHBand", 0x200),
            cols: !set("noVBand", 0x400),
        }
    }
    /// The parts a cell is in, the strongest first.
    fn of(
        &self,
        (row, rows): (usize, usize),
        (col, cols): (usize, usize),
        band: (u32, u32),
    ) -> Vec<&'static str> {
        let top = self.first_row && row == 0;
        let low = self.last_row && row + 1 == rows && rows > 1;
        let left = self.first_col && col == 0;
        let right = self.last_col && col + 1 >= cols && cols > 1;
        let mut all = Vec::new();
        for (is, name) in [
            (top && left, "nwCell"),
            (top && right, "neCell"),
            (low && left, "swCell"),
            (low && right, "seCell"),
            (top, "firstRow"),
            (low, "lastRow"),
            (left, "firstCol"),
            (right, "lastCol"),
        ] {
            if is {
                all.push(name);
            }
        }
        if self.rows && !top && !low {
            let at = (row - usize::from(self.first_row)) / band.0 as usize;
            all.push(["band1Horz", "band2Horz"][at % 2]);
        }
        if self.cols && !left && !right {
            let at = (col - usize::from(self.first_col).min(col)) / band.1 as usize;
            all.push(["band1Vert", "band2Vert"][at % 2]);
        }
        all
    }
}

struct Cell<'n> {
    node: &'n Node,
    at: usize,
    span: usize,
    rows: usize,
}
struct Row<'n> {
    node: &'n Node,
    before: usize,
    cells: Vec<Cell<'n>>,
    all: usize,
}

/// Where each cell stands, and how many columns and rows it takes.
fn placed<'n>(rows: &[&'n Node]) -> Vec<Row<'n>> {
    let number = |n: Option<&Node>, k: &str| {
        n.and_then(|p| child(p, k)?.trim().parse::<usize>().ok())
            .unwrap_or(0)
    };
    let mut all: Vec<Row<'n>> = Vec::new();
    // For each column the cell above that is still going on.
    let mut open: HashMap<usize, (usize, usize)> = HashMap::new();
    for (y, row) in rows.iter().enumerate() {
        let props = row.kid("trPr");
        let before = number(props, "gridBefore").min(COLUMNS);
        let mut at = before;
        let mut cells: Vec<Cell<'n>> = Vec::new();
        let mut nodes = Vec::new();
        within(row, "tc", &mut nodes);
        let mut still = HashMap::new();
        for node in nodes {
            if at >= COLUMNS {
                break;
            }
            let own = node.kid("tcPr");
            let span = number(own, "gridSpan").clamp(1, COLUMNS - at);
            let merged = own.and_then(|p| p.kid("vMerge"));
            let goes_on = merged.is_some_and(|m| val(m) != Some("restart"));
            // Cells of old files that only say that they belong to the one before.
            let beside = own
                .and_then(|p| p.kid("hMerge"))
                .is_some_and(|m| val(m) != Some("restart"));
            if beside && let Some(last) = cells.last_mut() {
                last.span += span;
            } else if goes_on && let Some(&(r, c)) = open.get(&at) {
                all[r].cells[c].rows += 1;
                still.insert(at, (r, c));
            } else {
                if merged.is_some() {
                    still.insert(at, (y, cells.len()));
                }
                cells.push(Cell {
                    node,
                    at,
                    span,
                    rows: 1,
                });
            }
            at += span;
        }
        open = still;
        all.push(Row {
            node: row,
            before,
            cells,
            all: (at + number(props, "gridAfter").min(COLUMNS)).min(COLUMNS),
        });
    }
    all
}

pub(super) fn table(walk: &mut Walk<'_, '_>, n: &Node, around: &Around) -> Option<Value> {
    let props = n.kid("tblPr");
    let (dress, parts, bands) = walk
        .common
        .sheet
        .dress(props.and_then(|p| child(p, "tblStyle")));
    let which = Parts::read(props);
    let own_edges = edges(props.and_then(|p| p.kid("tblBorders")), walk.board.look());
    let whole: Edges = [0, 1, 2, 3, 4, 5].map(|i| own_edges[i].or(dress.edges[i]));
    let own_margins = margins(props.and_then(|p| p.kid("tblCellMar")));
    let usual = [0.0, 5.4, 0.0, 5.4];
    let inset = [0, 1, 2, 3].map(|i| own_margins[i].or(dress.inset[i]).unwrap_or(usual[i]));
    let mut nodes = Vec::new();
    within(n, "tr", &mut nodes);
    nodes.retain(|r| {
        !r.kid("trPr")
            .is_some_and(|p| p.kids.iter().any(|k| gone(&k.name)))
    });
    if nodes.len() > ROWS {
        walk.common.cut = true;
        nodes.truncate(ROWS);
    }
    let rows = placed(&nodes);
    let across = rows.iter().map(|r| r.all).max().filter(|a| *a > 0)?;
    let wide = widths(n, &rows, across);
    let number = walk.common.table();
    let mut known: HashMap<Vec<&str>, (Dress, usize)> = HashMap::new();
    let mut made = Vec::new();
    let count = rows.len();
    for (y, row) in rows.iter().enumerate() {
        if walk.common.letters == 0 || walk.common.blocks == 0 {
            walk.common.cut = true;
            break;
        }
        let mut cells = Vec::new();
        for cell in &row.cells {
            walk.common.blocks = walk.common.blocks.saturating_sub(1);
            let names = which.of(
                (y, count),
                (cell.at, across.max(cell.at + cell.span)),
                bands,
            );
            let last = cell.at + cell.span >= across;
            let names = if last && which.last_col && !names.contains(&"lastCol") && cell.at > 0 {
                which.of((y, count), (across - 1, across), bands)
            } else {
                names
            };
            let next = known.len() + 1;
            let (own, same) = known
                .entry(names.clone())
                .or_insert_with(|| {
                    let part = names
                        .iter()
                        .filter_map(|n| parts.get(*n))
                        .fold(Dress::default(), |near, p| near.over(p));
                    (part, next)
                })
                .clone();
            let tc = cell.node.kid("tcPr");
            let direct = edges(tc.and_then(|t| t.kid("tcBorders")), walk.board.look());
            let edge_of = |side: usize| -> Edge {
                let inner = match side {
                    0 => y > 0,
                    1 => !last,
                    2 => y + cell.rows < count,
                    _ => cell.at > 0,
                };
                let between = 4 + side % 2;
                // A part is as wide as the table where it is made of rows, so only its rows meet.
                let part = if inner && side % 2 == 1 {
                    own.cell_edges[between].or(own.cell_edges[side])
                } else {
                    own.cell_edges[side].or(if inner { own.cell_edges[between] } else { None })
                };
                let table = whole[if inner { between } else { side }];
                direct[side].or(part).or(table).flatten()
            };
            let lines = [0, 1, 2, 3].map(|s| edge_told(edge_of(s)));
            let fill = tc
                .and_then(|t| t.kid("shd"))
                .map(|s| shade(s, walk.board.look()))
                .filter(|_| !plant("paper-cell-colours-lost"))
                .or(own.fill)
                .or(dress.fill)
                .flatten();
            let own_inset = margins(tc.and_then(|t| t.kid("tcMar")));
            let inner = Around {
                run: Rc::new(own.run.over(&dress.run)),
                para: Rc::new(own.para.over(&dress.para)),
                ground: fill.or(around.ground),
                deep: around.deep + 1,
                same: number * 1000 + same,
            };
            let blocks = walk.blocks(&cell.node.kids, &inner);
            let room =
                [0, 1, 2, 3].map(|i| rounded(own_inset[i].or(own.inset[i]).unwrap_or(inset[i])));
            cells.push(json!({
                "at": cell.at,
                "span": [cell.span, cell.rows],
                "fill": fill.map(crate::shapes::paint::told),
                "edges": lines,
                "inset": room,
                "anchor": tc.and_then(anchor).or(own.anchor).or(dress.anchor).unwrap_or(0),
                "turn": match tc.and_then(|t| child(t, "textDirection")) {
                    Some("btLr") => 270,
                    Some("tbRl" | "tbRlV") => 90,
                    _ => 0,
                },
                "blocks": blocks,
            }));
        }
        let props = row.node.kid("trPr");
        let high = props.and_then(|p| p.kid("trHeight"));
        let yes = |k| props.and_then(|p| p.kid(k)).is_some_and(on);
        made.push(json!({
            "high": rounded(high.and_then(|h| long(h, "val")).unwrap_or(0.0).clamp(0.0, 1600.0)),
            "exact": high.and_then(|h| word(h, "hRule")) == Some("exact"),
            "head": yes("tblHeader"),
            "whole": yes("cantSplit"),
            "before": row.before,
            "cells": cells,
        }));
    }
    // Where rows are left out, no cell goes on into them.
    let shown = made.len();
    for (y, row) in made
        .iter_mut()
        .enumerate()
        .filter(|_| shown < count && !plant("paper-cells-beyond-the-end"))
    {
        for cell in row["cells"].as_array_mut().into_iter().flatten() {
            let rows = cell["span"][1].as_u64().unwrap_or(1);
            cell["span"][1] = json!(rows.min((shown - y) as u64));
        }
    }
    // Before 2013 the words of the first column stood at the margin, since then its edge does.
    let out = if walk.common.settings.year < 15 && around.deep == 0 {
        inset[3]
    } else {
        0.0
    };
    let indent = props
        .and_then(|p| long(p.kid("tblInd")?, "w"))
        .or(dress.indent)
        .unwrap_or(0.0);
    let back = props.and_then(|p| p.kid("bidiVisual")).is_some_and(on);
    let table = json!({
        "wide": wide.iter().map(|w| rounded(*w)).collect::<Vec<_>>(),
        "share": share(props),
        "left": rounded((indent - out).clamp(-2000.0, 2000.0)),
        "align": props.and_then(side).or(dress.align).unwrap_or(0),
        "back": back,
        "rows": made,
    });
    let float = props.and_then(|p| p.kid("tblpPr"));
    Some(match float {
        Some(place) if walk.common.things > 0 && around.deep == 0 => {
            walk.common.things -= 1;
            json!({"float": thing::floating(place, wide.iter().sum(), json!({"t": table}))})
        }
        _ => json!({"t": table}),
    })
}

/// How much of the room it has a table takes, where the file says so; 0 where it does not.
fn share(props: Option<&Node>) -> f64 {
    let own = props.and_then(|p| p.kid("tblW"));
    let part = own.and_then(|w| {
        let v = word(w, "w")?;
        if let Some(v) = v.strip_suffix('%') {
            return Some(v.trim().parse::<f64>().ok()? / 100.0);
        }
        (word(w, "type") == Some("pct")).then_some(v.trim().parse::<f64>().ok()? / 5000.0)
    });
    part.filter(|v| (0.01..=3.0).contains(v))
        .map_or(0.0, |v| (v * 1000.0).round() / 1000.0)
}

/// The width of each column: what the file says of its columns, and where it does not, of cells.
fn widths(n: &Node, rows: &[Row<'_>], across: usize) -> Vec<f64> {
    let grid = n.kid("tblGrid");
    let mut wide: Vec<f64> = grid
        .into_iter()
        .flat_map(|g| g.all("gridCol"))
        .map(|c| long(c, "w").unwrap_or(0.0).clamp(0.0, 4000.0))
        .take(across)
        .collect();
    wide.resize(across, 0.0);
    // Files written by other programs say a width only in the cells, or the same for all columns.
    let same = wide.iter().all(|w| (w - wide[0]).abs() < 0.1);
    if across > 1 && same || wide.iter().any(|w| *w <= 0.0) {
        let mut said = vec![0.0; across];
        for cell in rows.iter().flat_map(|r| &r.cells).filter(|c| c.span == 1) {
            let own = cell.node.at(&["tcPr", "tcW"]);
            let own = own.filter(|w| matches!(word(w, "type"), None | Some("dxa")));
            if let Some(w) = own.and_then(|w| long(w, "w"))
                && let Some(s) = said.get_mut(cell.at)
            {
                *s = w.clamp(*s, 4000.0);
            }
        }
        for (w, s) in wide.iter_mut().zip(said) {
            if s > 0.0 {
                *w = s;
            }
        }
    }
    let known: Vec<f64> = wide.iter().copied().filter(|w| *w > 0.0).collect();
    let usual = if known.is_empty() {
        450.0 / across as f64
    } else {
        known.iter().sum::<f64>() / known.len() as f64
    };
    for w in &mut wide {
        if *w <= 0.0 {
            *w = usual;
        }
    }
    wide
}
