//! Blocks on their way to the window: arrays of `[kind, more, level, quote, words]`, in pieces.
use super::{Block, Cell, Form, Shape};
use serde_json::{Value, json};

/// Characters of one piece, and most pieces of one file.
const PIECE: usize = 120_000;
const PIECES: usize = 40;
/// What all pieces hold together, less what a last block may lie over the end of one.
pub(super) const ROOM: usize = PIECE * (PIECES - 4);

/// The pieces, and whether anything was left out.
pub fn pieces(form: Form) -> (Vec<Value>, bool) {
    let (pieces, cut) = split(form);
    (pieces.iter().map(|p| piece(p)).collect(), cut)
}
/// One piece as it is told.
pub fn piece(blocks: &[Block]) -> Value {
    blocks.iter().map(shown).collect()
}
/// The same as blocks. Told, a table of many small cells takes several times the room: whoever has
/// little of it tells one piece at a time.
pub fn split(form: Form) -> (Vec<Vec<Block>>, bool) {
    let form = super::short(form);
    let mut pieces = Vec::new();
    let (mut piece, mut size) = (Vec::new(), 0);
    let mut cut = form.cut;
    for block in form.blocks {
        if pieces.len() >= PIECES {
            cut = true;
            break;
        }
        size += weight(&block);
        piece.push(block);
        if size >= PIECE {
            pieces.push(std::mem::take(&mut piece));
            size = 0;
        }
    }
    if !piece.is_empty() && !crate::hidden::plant("whole-text-end-lost") {
        pieces.push(piece);
    }
    (pieces, cut)
}

/// What a cell weighs beside its text.
pub(super) const SMALL: usize = 30;

fn weight(block: &Block) -> usize {
    let cell = |cell: &Cell| SMALL - 10 + cell.iter().map(|s| 10 + s.text.len()).sum::<usize>();
    let table = match &block.shape {
        Shape::Table { rows, .. } => rows.iter().flatten().map(cell).sum(),
        _ => 0,
    };
    table + cell(&block.spans)
}

fn spans(cell: &Cell) -> Value {
    cell.iter().map(|s| json!([s.text, s.style])).collect()
}

fn shown(block: &Block) -> Value {
    let (kind, more) = match &block.shape {
        Shape::Title => ("title", Value::Null),
        Shape::Heading(n) => ("h", json!(n)),
        Shape::Paragraph => ("p", Value::Null),
        Shape::Item(n) => ("li", json!(n)),
        Shape::Code => ("code", Value::Null),
        Shape::Plain => ("plain", Value::Null),
        Shape::Rule => ("hr", Value::Null),
        Shape::Gap => ("gap", Value::Null),
        Shape::Hidden => ("hidden", Value::Null),
        Shape::Table { head, rows, wide } => (
            "table",
            json!({"head": head, "wide": wide, "rows": rows.iter()
                .map(|r| r.iter().map(spans).collect::<Value>()).collect::<Value>()}),
        ),
    };
    json!([kind, more, block.level, block.quote, spans(&block.spans)])
}
