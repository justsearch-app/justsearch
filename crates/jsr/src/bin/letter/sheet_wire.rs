//! What a helper says about a workbook, checked in the window's own process before the page gets
//! it. The helper has read a stranger's file: only numbers, colours and words of this form pass,
//! and never more of them than a page can hold.
use jsr_office::sheet::{
    MAX_CELLS, MAX_CHARS, MAX_COLUMNS, MAX_JOINED, MAX_NAME, MAX_PIECES, MAX_ROWS, MAX_SHEETS,
    MAX_SIZE, MAX_SIZES, MAX_THINGS, MAX_WORDS, apart,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const COLOR: u32 = 0xff_ffff;
const LOOKS: usize = 20_000;
const FONTS: usize = 500;
/// Letters of a font's name, and the parts the words of one cell can have.
const FONT_NAME: usize = 64;
/// Longest side of a thing on a sheet in pixels.
const THING: f64 = 200_000.0;
const PARTS: usize = 200;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Workbook {
    pub pieces: u32,
    pub cut: bool,
    first: usize,
    fonts: Vec<String>,
    looks: Vec<Look>,
    sheets: Vec<Sheet>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Look {
    size: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font: Option<usize>,
    #[serde(default, skip_serializing_if = "is_off")]
    bold: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    italic: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    struck: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    wrap: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    shrink: bool,
    #[serde(default, skip_serializing_if = "is_none")]
    under: u8,
    #[serde(default, skip_serializing_if = "is_none")]
    raised: u8,
    #[serde(default, skip_serializing_if = "is_none")]
    across: u8,
    #[serde(default, skip_serializing_if = "is_none")]
    down: u8,
    #[serde(default, skip_serializing_if = "is_none")]
    indent: u8,
    #[serde(default, skip_serializing_if = "is_level")]
    turn: i16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edges: Option<[(u8, u32); 4]>,
}
fn is_off(v: &bool) -> bool {
    !v
}
fn is_none(v: &u8) -> bool {
    *v == 0
}
fn is_level(v: &i16) -> bool {
    *v == 0
}

/// First, last, pixels where it is not the usual size, look.
type Size = (u32, u32, Option<u32>, usize);
type Thing = (u32, u32, f64, u32, f64, u32, f64, u32, f64);
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    name: String,
    hidden: bool,
    tab: Option<u32>,
    width: u32,
    height: u32,
    wide: Vec<Size>,
    high: Vec<Size>,
    fixed: (u32, u32),
    joined: Vec<[u32; 4]>,
    lines: bool,
    right: bool,
    /// A chart that is a sheet of its own.
    bare: bool,
    /// First and last of the rows left out before later ones.
    gap: Option<(u32, u32)>,
    /// Number, then first and last corner: row, pixels into it, column, pixels into it.
    things: Vec<Thing>,
    rows: u32,
    columns: u32,
}

fn name_of_font(name: &str) -> bool {
    let fine = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
    !name.is_empty() && name.chars().count() <= FONT_NAME && name.chars().all(fine)
}

impl Look {
    fn sound(&self, fonts: usize) -> bool {
        let color = |c: Option<u32>| c.is_none_or(|c| c <= COLOR);
        self.size <= 4_090
            && self.font.is_none_or(|n| n < fonts)
            && self.under <= 2
            && self.raised <= 2
            && self.across <= 6
            && self.down <= 2
            && ((-90..=90).contains(&self.turn) || self.turn == 255)
            && color(self.color)
            && color(self.fill)
            && self
                .edges
                .is_none_or(|all| all.iter().all(|(edge, c)| *edge <= 8 && *c <= COLOR))
    }
}
impl Sheet {
    fn sound(&self, looks: usize) -> bool {
        // In order and apart from each other, so that a place is found by halving.
        let sizes = |all: &[Size], most: u32| {
            let mut last = 0;
            all.len() <= MAX_SIZES
                && all.iter().all(|(from, to, size, look)| {
                    let fits = *from > last && from <= to && *to <= most;
                    last = *to;
                    fits && size.is_none_or(|s| s <= MAX_SIZE) && *look < looks
                })
        };
        self.name.chars().count() <= MAX_NAME
            && !self.name.contains(char::is_control)
            && self.tab.is_none_or(|c| c <= COLOR)
            && self.width <= MAX_SIZE
            && self.height <= MAX_SIZE
            && sizes(&self.wide, MAX_COLUMNS)
            && sizes(&self.high, MAX_ROWS)
            && self.fixed.0 <= MAX_ROWS
            && self.fixed.1 <= MAX_COLUMNS
            && self.joined.len() <= MAX_JOINED
            && self.joined.iter().all(|[a, b, c, d]| {
                *a >= 1 && a <= b && *b <= MAX_ROWS && *c >= 1 && c <= d && *d <= MAX_COLUMNS
            })
            && {
                // From above, and none over another: of such a block of cells never holds many.
                let mut own = self.joined.clone();
                apart(&mut own);
                own == self.joined
            }
            && self.things.iter().all(|t| {
                let into = |v: f64| (0.0..=THING).contains(&v);
                (1..=MAX_ROWS).contains(&t.1)
                    && (1..=MAX_COLUMNS).contains(&t.3)
                    && t.5 <= MAX_ROWS
                    && t.7 <= MAX_COLUMNS
                    && (t.5 == 0) == (t.7 == 0)
                    && [t.2, t.4, t.6, t.8].into_iter().all(into)
            })
            && self.gap.is_none_or(|(from, to)| {
                from >= 1 && from <= to && to < self.rows && self.high.is_empty()
            })
            && self.rows <= MAX_ROWS
            && self.columns <= MAX_COLUMNS
    }
}

/// Counts what has come of one workbook, so that many parts cannot be more than one may hold.
pub struct Check {
    sheets: Vec<u32>,
    looks: usize,
    cells: usize,
    chars: usize,
}

pub fn workbook(notes: &str) -> Option<(Workbook, Check)> {
    let all: Workbook = serde_json::from_str(notes).ok()?;
    let sound = all.pieces as usize <= MAX_PIECES
        && (1..=MAX_SHEETS).contains(&all.sheets.len())
        && all.first < all.sheets.len()
        && all.fonts.len() <= FONTS
        && all.fonts.iter().all(|n| name_of_font(n))
        && (1..=LOOKS).contains(&all.looks.len())
        && all.looks.iter().all(|l| l.sound(all.fonts.len()))
        && all.sheets.iter().all(|s| s.sound(all.looks.len()))
        // Numbered one after the other, through all sheets.
        && (1..).zip(all.sheets.iter().flat_map(|s| &s.things)).all(|(n, t)| t.0 == n)
        && all.things() <= MAX_THINGS;
    let check = Check {
        sheets: vec![0; all.sheets.len()],
        looks: all.looks.len(),
        cells: 0,
        chars: 0,
    };
    (sound || jsr_engine::plant("desktop-sheet-unchecked")).then_some((all, check))
}

impl Check {
    /// One part: `[[sheet, row, [cell, ...]], ...]`, every row once and in order.
    pub fn piece(&mut self, notes: &str) -> Option<Value> {
        let piece: Value = serde_json::from_str(notes).ok()?;
        for row in piece.as_array()? {
            let [sheet, number, cells] = &row.as_array()?[..] else {
                return None;
            };
            let last = self.sheets.get_mut(small(sheet)? as usize)?;
            let number = small(number)?;
            if number <= *last || number > MAX_ROWS {
                return None;
            }
            *last = number;
            let mut before = 0;
            for cell in cells.as_array()? {
                before = self.cell(cell.as_array()?, before)?;
            }
        }
        Some(piece)
    }

    /// The last column of a sound cell that stands after `before`.
    fn cell(&mut self, cell: &[Value], before: u32) -> Option<u32> {
        self.cells += 1;
        let (column, look) = (small(cell.first()?)?, cell.get(1)?);
        if column <= before || column > MAX_COLUMNS || self.cells > MAX_CELLS {
            return None;
        }
        self.look(look)?;
        match &cell[2..] {
            [last] => small(last).filter(|n| (column..=MAX_COLUMNS).contains(n)),
            [sort, words, sign @ ..] if sign.len() < 2 => {
                ["t", "n", "g", "m"]
                    .contains(&sort.as_str()?)
                    .then_some(())?;
                for sign in sign {
                    self.said(sign)?;
                }
                match words {
                    Value::Array(parts) if parts.len() <= PARTS => {
                        for part in parts {
                            let [words, look] = &part.as_array()?[..] else {
                                return None;
                            };
                            self.said(words)?;
                            self.look(look)?;
                        }
                    }
                    words => self.said(words)?,
                }
                Some(column)
            }
            _ => None,
        }
    }
    fn look(&self, look: &Value) -> Option<()> {
        ((small(look)? as usize) < self.looks).then_some(())
    }
    fn said(&mut self, words: &Value) -> Option<()> {
        let words = words.as_str()?;
        self.chars += words.len();
        // The signs a format puts around a number come on top of what the file holds.
        let steers = |c: char| c.is_control() && !matches!(c, '\n' | '\t');
        (words.chars().count() <= 2 * MAX_WORDS
            && self.chars <= 2 * MAX_CHARS
            && !words.contains(steers))
        .then_some(())
    }
}

fn small(v: &Value) -> Option<u32> {
    u32::try_from(v.as_u64()?).ok()
}

impl Workbook {
    /// How many things lie on its sheets.
    pub fn things(&self) -> usize {
        self.sheets.iter().map(|s| s.things.len()).sum()
    }
    /// The names on its tabs, in the form `beside` compares: its saved text has them as lines.
    pub fn names(&self) -> std::collections::HashSet<String> {
        let names = self.sheets.iter().map(|s| &s.name);
        names.map(|n| jsr_office::form::squeezed(n)).collect()
    }
}

/// Lines the search found words in that no cell shows: comments, heads and feet of the printed
/// page, and text boxes. A line that is a row of cells is not one of them.
fn beside(text: &str, seen: &std::collections::HashSet<String>) -> Vec<String> {
    const LINES: usize = 2_000;
    const LONG: usize = 4_000;
    let mut told = std::collections::HashSet::new();
    let lines = text.lines().filter(|line| {
        // A number can be written in another way than the search reads it.
        !line.contains('\t')
            && line.chars().any(char::is_alphabetic)
            && !seen.contains(&jsr_office::form::squeezed(line))
            && told.insert(line.to_owned())
    });
    let short = |line: &str| line.trim().chars().take(LONG).collect();
    lines.take(LINES).map(short).collect()
}

/// What the search knows of a workbook and no cell shows.
pub struct Beside {
    pub lines: Vec<String>,
    known: bool,
}
impl Beside {
    /// Without the text, or with only a part of the cells, nobody knows what is missing in them.
    pub fn new(text: Option<&str>, seen: &std::collections::HashSet<String>) -> Self {
        Self {
            lines: text.map_or_else(Vec::new, |t| beside(t, seen)),
            known: text.is_some(),
        }
    }
    /// Whether the things on the cells may still say something the cells don't.
    pub fn more(&self) -> bool {
        !self.lines.is_empty() || !self.known && !jsr_engine::plant("desktop-cut-sheet-things-mute")
    }
    /// The words of one thing that lies on the cells, `{"text": ...}`: they are taken from the
    /// lines.
    pub fn lying(&mut self, notes: &str) -> Option<String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Said {
            text: String,
        }
        const LONG: usize = 100_000;
        let Said { text } = serde_json::from_str(notes).ok()?;
        if text.len() > LONG || !text.contains(char::is_alphanumeric) {
            return None;
        }
        let own = text.lines().map(jsr_office::form::squeezed);
        let own: std::collections::HashSet<_> = own.collect();
        self.lines
            .retain(|line| !own.contains(&jsr_office::form::squeezed(line)));
        Some(text)
    }
}

/// The words of the cells of one part, in the form `beside` compares.
pub fn shown(piece: &Value, all: &mut std::collections::HashSet<String>) {
    let cells = piece.as_array().into_iter().flatten();
    for cell in cells.filter_map(|row| row.get(2)?.as_array()).flatten() {
        let words = match cell.get(3) {
            Some(Value::String(words)) => words.clone(),
            Some(Value::Array(parts)) => {
                let words = parts.iter().filter_map(|p| p.get(0)?.as_str());
                words.collect()
            }
            _ => continue,
        };
        all.insert(jsr_office::form::squeezed(&words));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn about() -> Value {
        json!({"pieces": 1, "cut": false, "first": 0, "fonts": ["Calibri"],
            "looks": [{"size": 110, "font": 0}, {"size": 110, "fill": 255, "edges": [[2, 0], [0, 0], [0, 0], [8, 255]]}],
            "sheets": [{"name": "Kasse", "hidden": false, "tab": null, "width": 64, "height": 20,
                "wide": [[1, 1, 100, 0]], "high": [[3, 5, 0, 1]], "fixed": [1, 0], "joined": [[1, 1, 1, 3]],
                "lines": true, "right": false, "rows": 9, "columns": 3, "bare": false,
                "things": [[1, 1, 2.5, 1, 0, 4, 0, 3, 9]]}]})
    }

    #[test]
    fn a_helper_can_only_say_what_a_sheet_is_made_of() {
        assert!(workbook(&about().to_string()).is_some());
        for (at, bad) in [
            ("/fonts/0", json!("x;background:url(y)")),
            ("/fonts/0", json!("a\"")),
            ("/sheets/0/name", json!("Kas\u{1b}se")),
            ("/sheets/0/width", json!(MAX_SIZE + 1)),
            ("/looks/0/font", json!(1)),
            ("/looks/1/fill", json!(0x0100_0000)),
            ("/looks/1/edges/0/0", json!(9)),
            ("/looks/0/size", json!(5000)),
            ("/sheets/0/wide/0/2", json!(100_000)),
            ("/sheets/0/wide/0/1", json!(16_385)),
            ("/sheets/0/high/0/3", json!(2)),
            ("/sheets/0/joined/0/0", json!(0)),
            ("/sheets/0/joined", json!([[1, 1, 1, 3], [1, 2, 3, 4]])),
            ("/sheets/0/joined", json!([[2, 2, 1, 3], [1, 1, 1, 3]])),
            ("/sheets/0/things/0/0", json!(2)),
            ("/sheets/0/things/0/1", json!(0)),
            ("/sheets/0/things/0/3", json!(16_385)),
            ("/sheets/0/things/0/5", json!(1_048_577)),
            ("/sheets/0/things/0/7", json!(0)),
            ("/sheets/0/things/0/2", json!(-1)),
            ("/sheets/0/things/0/8", json!(200_001)),
            ("/sheets/0/things/0/8", json!("9")),
            (
                "/sheets/0/things",
                (1..=MAX_THINGS + 1)
                    .map(|n| json!([n, 1, 0, 1, 0, 0, 1, 0, 1]))
                    .collect(),
            ),
            ("/sheets/0/rows", json!(1_048_577)),
            ("/sheets/0/name", json!("x".repeat(MAX_NAME + 1))),
            ("/first", json!(1)),
            ("/pieces", json!(MAX_PIECES + 1)),
            ("/sheets", json!([])),
            ("/looks", json!([])),
        ] {
            let mut all = about();
            *all.pointer_mut(at).expect(at) = bad;
            assert!(workbook(&all.to_string()).is_none(), "{at}");
        }
        let mut more = about();
        more["sheets"][0]["href"] = json!("https://example.org");
        assert!(workbook(&more.to_string()).is_none());
        let mut twice = about();
        twice["sheets"][0]["high"] = json!([[3, 5, 0, 1], [5, 6, 0, 1]]);
        assert!(workbook(&twice.to_string()).is_none());
        // Rows are left out only between rows, and only of a list, which has no heights.
        let mut list = about();
        list["sheets"][0]["high"] = json!([]);
        for (gap, sound) in [
            (json!([4, 8]), true),
            (json!([4, 9]), false),
            (json!([0, 8]), false),
            (json!([5, 4]), false),
        ] {
            list["sheets"][0]["gap"] = gap;
            assert_eq!(workbook(&list.to_string()).is_some(), sound);
        }
        list["sheets"][0]["gap"] = json!([4, 8]);
        list["sheets"][0]["high"] = json!([[3, 5, 0, 1]]);
        assert!(workbook(&list.to_string()).is_none());
    }

    #[test]
    fn every_row_and_cell_comes_once_in_order_and_in_its_form() {
        let check = || workbook(&about().to_string()).expect("sound").1;
        let good = json!([
            [
                0,
                1,
                [[1, 0, "t", "Summe"], [2, 1, "n", "5.00", "€"], [3, 1, 9]]
            ],
            [0, 2, [[1, 0, "t", [["a", 0], ["b", 1]]]]]
        ]);
        assert!(check().piece(&good.to_string()).is_some());
        for bad in [
            json!([[1, 1, []]]),
            json!([[0, 0, []]]),
            json!([[0, 2, []], [0, 2, []]]),
            json!([[0, 1, [[2, 0, 2], [2, 0, 2]]]]),
            json!([[0, 1, [[1, 0, 5], [4, 0, 5]]]]),
            json!([[0, 1, [[1, 2, 1]]]]),
            json!([[0, 1, [[1, 0, "x", "a"]]]]),
            json!([[0, 1, [[1, 0, "t", "a\u{7}"]]]]),
            json!([[0, 1, [[1, 0, "t", 5]]]]),
            json!([[0, 1, [[1, 0, "t", "a", "b", "c"]]]]),
            json!([[0, 1, [[1, 0, "t", [["a", 7]]]]]]),
            json!([[0, 1, [[16_385, 0, 16_385]]]]),
            json!([[0, 1]]),
            json!({}),
        ] {
            assert!(check().piece(&bad.to_string()).is_none(), "{bad}");
        }
        // A row that came in an earlier part does not come again.
        let mut one = check();
        assert!(one.piece("[[0,5,[]]]").is_some());
        assert!(one.piece("[[0,5,[]]]").is_none());
        one.cells = MAX_CELLS;
        assert!(one.piece("[[0,6,[[1,0,1]]]]").is_none());
        one.cells = 0;
        one.chars = 2 * MAX_CHARS;
        assert!(one.piece("[[0,7,[[1,0,\"t\",\"a\"]]]]").is_none());
    }

    #[test]
    fn a_comment_is_beside_the_cells_and_a_row_is_not() {
        let mut seen = workbook(&about().to_string()).expect("sound").0.names();
        shown(
            &json!([[
                0,
                1,
                [
                    [1, 0, "t", "Alpha one"],
                    [2, 0, "t", [["Be", 0], ["ta", 0]]]
                ]
            ]]),
            &mut seen,
        );
        // What a text box says is not told a second time beside the cells.
        let mut left = Beside::new(Some("Zur Fähre!\nA remark by Kim"), &seen);
        assert_eq!(
            left.lying(r#"{"text":"Plan\nzur fähre\n"}"#).as_deref(),
            Some("Plan\nzur fähre\n")
        );
        assert_eq!(left.lines, ["A remark by Kim"]);
        for none in [
            r#"{"text":" \n"}"#,
            r#"{"text":"a","href":"b"}"#,
            r#"{"text":5}"#,
        ] {
            assert!(left.lying(none).is_none(), "{none}");
        }
        let text = "Kasse\nAlpha one\nBeta\nx\ty\n12.50\nA remark by Kim\nA remark by Kim\n";
        assert_eq!(beside(text, &seen), ["A remark by Kim"]);
    }

    #[test]
    fn where_only_a_part_of_the_cells_came_the_things_on_them_are_still_asked() {
        let seen = workbook(&about().to_string()).expect("sound").0.names();
        assert!(!Beside::new(Some("12.50"), &seen).more());
        let mut part = Beside::new(None, &seen);
        assert!(part.more());
        assert_eq!(part.lying(r#"{"text":"Go"}"#).as_deref(), Some("Go"));
        assert!(part.more() && part.lines.is_empty());
    }
}
