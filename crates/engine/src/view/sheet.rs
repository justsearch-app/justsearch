//! A small view of actual cell addresses and saved display values; never a workbook renderer.
use crate::locations::visit_cells;
use jsr_record::{Hidden, Record};

#[derive(Clone, Copy, Debug)]
pub enum SheetFocus {
    First,
    Byte(usize),
}
#[derive(Debug)]
pub struct SheetCell {
    pub row: usize,
    pub column: usize,
    pub value: String,
    pub cited: bool,
}
#[derive(Debug)]
pub struct SheetExcerpt {
    pub sheet: String,
    pub cells: Vec<SheetCell>,
    /// The excerpt is the whole saved text: one sheet, every cell drawn unshortened,
    /// nothing hidden and no other words (notes, headers) beside the sheet name.
    pub whole: bool,
}

pub(super) fn excerpt(
    r: &Record<'_>,
    text: &str,
    hidden: &[Hidden],
    focus: SheetFocus,
) -> Option<SheetExcerpt> {
    let maker = std::str::from_utf8(r.maker).ok()?;
    let kind = maker.split([' ', ':']).next()?;
    // Current ODS saved locations can include unmarked hidden rows, columns, and
    // sheets. The older binary format has no corresponding visible-cell proof.
    // Keep their saved-text reading, but do not paint those values as visible cells.
    if kind != "xlsx" || !maker.ends_with("-l2") {
        return None;
    }
    let part = |name: &str| r.parts.iter().find(|p| p.name == name).map(|p| p.bytes);
    let bytes = part("field-locations")?;
    if bytes.len() > 1_048_576 || !bytes.ends_with(b"\n") {
        return None;
    }
    // Unknown or invalid visibility evidence must not turn a hidden value into a drawn cell.
    if hidden.is_empty()
        && let Some(part) = part("evidence")
    {
        jsr_record::Evidence::parse(std::str::from_utf8(part).ok()?, text).ok()??;
    }
    grid(text, std::str::from_utf8(bytes).ok()?, hidden, focus)
}

fn grid(text: &str, map: &str, hidden: &[Hidden], focus: SheetFocus) -> Option<SheetExcerpt> {
    let visible = |start: usize, end: usize| {
        let i = hidden.partition_point(|h| h.end <= start);
        hidden.get(i).is_none_or(|h| h.start >= end)
    };
    let mut choice = None;
    visit_cells(text, map, |sheet, heading, row, col, start, end| {
        if choice.is_some() || !visible(start, end) {
            return;
        }
        let at_cell = match focus {
            SheetFocus::First => false,
            SheetFocus::Byte(b) if (start..end).contains(&b) => true,
            SheetFocus::Byte(b)
                if (heading..heading + sheet.len()).contains(&b)
                    && visible(heading, heading + sheet.len()) =>
            {
                false
            }
            SheetFocus::Byte(_) => return,
        };
        choice = Some((sheet, row, col, at_cell));
    })?;
    let (sheet, r, c, at_cell) = choice?;
    let first_col = c.saturating_sub(2).max(1);
    let first_row = r.saturating_sub(2).max(1);
    let mut cells = Vec::new();
    let mut first_rows = Vec::new();
    let (mut all, mut shortened, mut covered, mut last) = (0, false, Vec::new(), None);
    visit_cells(text, map, |name, heading, row, column, start, end| {
        all += 1;
        if last != Some(heading) {
            last = Some(heading);
            covered.push((heading, heading + name.len()));
        }
        covered.push((start, end));
        if name != sheet || !(first_col..first_col + 6).contains(&column) || !visible(start, end) {
            return;
        }
        if at_cell {
            if row != 1 && !(first_row..first_row + 6).contains(&row) {
                return;
            }
        } else if first_rows.last() != Some(&row) {
            if first_rows.len() == 6 {
                return;
            }
            first_rows.push(row);
        }
        let value = &text[start..end];
        let cited = matches!(focus, SheetFocus::Byte(b) if (start..end).contains(&b));
        // A shortened cited cell must never take a word outside the excerpt as shown evidence.
        let mut chars = value.chars();
        let mut short: String = chars.by_ref().take(180).collect();
        if chars.next().is_some() {
            if cited {
                return;
            }
            short.push('…');
            shortened = true;
        }
        cells.push(SheetCell {
            row,
            column,
            value: short,
            cited,
        });
    })?;
    if cells.is_empty() || at_cell && !cells.iter().any(|c| c.cited) {
        return None;
    }
    let mut at = 0;
    let mut bare = true;
    for &(a, b) in &covered {
        bare &= text.get(at..a).is_some_and(|gap| gap.trim().is_empty());
        at = at.max(b);
    }
    bare &= text[at..].trim().is_empty();
    let whole = hidden.is_empty() && !shortened && all == cells.len() && bare;
    Some(SheetExcerpt {
        sheet: sheet.to_owned(),
        cells,
        whole,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_current_visible_grid_is_displayable() {
        let map = b"0 5 6 11 8 3\n";
        // Same plausible coordinates in all four cases. Addresses alone cannot
        // prove an older binary sheet or an ODS hidden cell is visibly displayed.
        for (maker, drawn) in [
            (b"xlsx fixture-l2".as_slice(), true),
            (b"xlsx fixture-l1", false),
            (b"ods fixture-l2", false),
            (b"xls fixture-l2", false),
        ] {
            let mut r = Record {
                bytes: &[],
                key: &[],
                fingerprint: &[],
                kind: "text",
                form: 1,
                given: &[],
                maker,
                bounds: &[],
                parts: vec![jsr_record::Part {
                    name: "field-locations",
                    bytes: map,
                }],
            };
            assert_eq!(
                excerpt(&r, "Bench\nLatch", &[], SheetFocus::First).is_some(),
                drawn
            );
            r.parts.push(jsr_record::Part {
                name: "evidence",
                bytes: b"unrecognized visibility record",
            });
            assert!(excerpt(&r, "Bench\nLatch", &[], SheetFocus::First).is_none());
        }
    }

    #[test]
    fn exact_addresses_only_and_no_hidden_neighbor_or_ambiguous_sheet() {
        let text = "Bench\nPart\tQty\nCobalt shuttle\tSecret\t19\nStore\nFine wheel";
        let map = "0 5 6 10 1 1\n0 5 11 14 1 6\n0 5 15 29 8 3\n0 5 30 36 8 4\n0 5 37 39 8 6\n40 45 46 56 8 3\n";
        let hidden = [Hidden {
            start: 30,
            end: 36,
            tokens: "hidden-column".into(),
        }];
        let view = grid(text, map, &hidden, SheetFocus::Byte(20)).unwrap();
        assert_eq!(view.sheet, "Bench");
        assert_eq!(
            view.cells
                .iter()
                .map(|c| (c.row, c.column, c.value.as_str(), c.cited))
                .collect::<Vec<_>>(),
            [
                (1, 1, "Part", false),
                (1, 6, "Qty", false),
                (8, 3, "Cobalt shuttle", true),
                (8, 6, "19", false)
            ]
        );
        let heading = grid(text, map, &hidden, SheetFocus::Byte(42)).unwrap();
        assert_eq!(heading.sheet, "Store");
        assert!(heading.cells.iter().all(|c| !c.cited));
        assert!(grid(text, map, &hidden, SheetFocus::Byte(31)).is_none());
        assert!(grid(text, map, &hidden, SheetFocus::Byte(29)).is_none());
        assert!(
            grid(
                text,
                &format!("{map}0 5 15 29 8 3\n"),
                &hidden,
                SheetFocus::First
            )
            .is_none()
        );
        assert_eq!(
            grid(text, map, &hidden, SheetFocus::Byte(48))
                .unwrap()
                .sheet,
            "Store"
        );
    }

    #[test]
    fn whole_only_when_the_cells_are_all_the_saved_text() {
        let text = "Bench\nPart\tQty\nCobalt\t19\n";
        let map = "0 5 6 10 1 1\n0 5 11 14 1 2\n0 5 15 21 2 1\n0 5 22 24 2 2\n";
        let view = grid(text, map, &[], SheetFocus::First).unwrap();
        assert_eq!(view.cells.len(), 4);
        assert!(view.whole);
        // A note or footer beside the cells is words the table does not show.
        assert!(
            !grid(&format!("{text}Page 1\n"), map, &[], SheetFocus::First)
                .unwrap()
                .whole
        );
        // A second sheet is not drawn.
        let two = format!("{text}Store\nWheel\n");
        let more = format!("{map}25 30 31 36 1 1\n");
        assert!(!grid(&two, &more, &[], SheetFocus::First).unwrap().whole);
        // Anything hidden keeps the saved text with its underlines.
        let hidden = [Hidden {
            start: 25,
            end: 30,
            tokens: "hidden-sheet".into(),
        }];
        assert!(!grid(&two, &more, &hidden, SheetFocus::First).unwrap().whole);
        // A seventh row is left out of the drawn grid.
        let tall: String = (1..=7).map(|r| format!("v{r}\n")).collect();
        let mut at = 6;
        let tall_map: String = (1..=7)
            .map(|r| {
                let line = format!("0 5 {at} {} {r} 1\n", at + 2);
                at += 3;
                line
            })
            .collect();
        let tall_view = grid(&format!("Bench\n{tall}"), &tall_map, &[], SheetFocus::First).unwrap();
        assert_eq!(tall_view.cells.len(), 6);
        assert!(!tall_view.whole);
    }
}
