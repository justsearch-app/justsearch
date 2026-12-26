//! What every reader of a workbook does with the parts it found.
use super::look::{Font, Looks};
use super::number::Shown;
use super::{Cell, Cells, MAX_WORDS, Row, Sheet, Size, Sort};
use crate::format;
use std::collections::{BTreeMap, HashMap};

/// The parts of a text with the font of each, where it has one of its own.
pub(super) type Rich = Vec<(String, Option<Font>)>;

/// Pixels of a column so many letters wide, as Excel counts them (18.3.1.13).
pub(super) fn wide(letters: f64, digit: f64) -> u32 {
    let pixels = ((256.0 * letters + (128.0 / digit).trunc()) / 256.0 * digit).trunc();
    pixels.clamp(0.0, f64::from(super::MAX_SIZE)) as u32
}
/// The widest digit of the workbook's usual font, in pixels.
pub(super) fn digit(font: &Font) -> f64 {
    let share = match font.name.to_ascii_lowercase().as_str() {
        "calibri" | "carlito" | "times new roman" => 0.507,
        "aptos narrow" | "arial narrow" => 0.48,
        "verdana" => 0.636,
        "courier new" | "consolas" => 0.6,
        _ => 0.556,
    };
    let size = if font.size == 0 { 110 } else { font.size };
    (f64::from(size) / 10.0 * 96.0 / 72.0 * share)
        .round()
        .max(1.0)
}

/// Puts the rows into their sheet: in order, and without what is not seen.
pub(super) fn laid(mut rows: BTreeMap<u32, Cells>, to: &mut Sheet, looks: &Looks) {
    if !crate::hidden::plant("sheet-joined-cells-overlap") {
        super::apart(&mut to.joined);
    }
    alone(&mut rows, &to.joined);
    let high: HashMap<u32, usize> = to.high.iter().map(|z| (z.first, z.look)).collect();
    shortened(&mut to.wide);
    let dressed: Vec<Size> = to
        .wide
        .iter()
        .filter(|z| !looks.bare(z.look))
        .copied()
        .collect();
    for (number, cells) in rows {
        let row = high.get(&number).copied().unwrap_or(0);
        let cells = cells.finish(looks, row, &dressed);
        if !cells.is_empty() {
            to.rows.push(Row { number, cells });
        }
    }
    shortened(&mut to.high);
}

/// Of cells that are one only the first says anything; the others keep their frames.
fn alone(rows: &mut BTreeMap<u32, Cells>, joined: &[[u32; 4]]) {
    let (mut next, mut all) = (joined.iter().peekable(), super::Joined::default());
    for (&row, cells) in rows {
        while let Some(one) = next.next_if(|one| one[0] <= row) {
            all.add(*one);
        }
        for cell in &mut cells.all {
            if let Some([top, _, left, _]) = all.at(row, cell.column)
                && (row, cell.column) != (*top, *left)
                && !crate::hidden::plant("sheet-joined-cells-speak")
            {
                cell.words.clear();
                cell.before.clear();
            }
        }
    }
}

/// In order and without overlaps, neighbours that are the same as one stretch.
pub(super) fn shortened(sizes: &mut Vec<Size>) {
    sizes.sort_by_key(|z| z.first);
    sizes.dedup_by(|next, last| {
        let same = next.size == last.size && next.look == last.look && next.first == last.last + 1;
        if same {
            last.last = next.last;
        }
        same || next.first <= last.last
    });
}

/// Puts words into their cell. A format can put words of its own around them.
pub(super) fn worded(
    cell: &mut Cell,
    parts: &[(String, Option<Font>)],
    code: &str,
    looks: &mut Looks,
) {
    let look = cell.look;
    if let [(text, _)] = parts
        && format::sections(code).is_some_and(|s| s.len() == 4)
    {
        cell.words = vec![(format::text(text, code, MAX_WORDS), look)];
        return;
    }
    for (text, font) in parts {
        let own = match font {
            Some(font) => {
                let mut own = looks.get(look);
                own.font = font.clone();
                // Only the letters of a part differ; what is around them is the cell's.
                (own.fill, own.edges) = (None, Default::default());
                looks.number(own)
            }
            None => look,
        };
        cell.words.push((text.clone(), own));
    }
}

/// Puts a number as it is shown into its cell.
pub(super) fn valued(cell: &mut Cell, shown: Shown, looks: &mut Looks) {
    cell.sort = if shown.general {
        Sort::General
    } else {
        Sort::Number
    };
    let mut look = cell.look;
    if let Some(color) = shown.color {
        let mut own = looks.get(look);
        own.font.color = Some(color);
        look = looks.number(own);
        cell.look = look;
    }
    cell.before = shown.before;
    cell.words = vec![(shown.text, look)];
}
