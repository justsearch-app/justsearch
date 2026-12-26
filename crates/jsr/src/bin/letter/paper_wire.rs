//! What a helper may say about a Word file. It has taken a stranger's file apart: only numbers
//! within their limits, colours, words and the names of fonts pass, each at its place, and every
//! number that names a look, a head, a note or a section names one that is there.
use crate::shapes_wire::{Color, Font, Frame, Item, N, Words, sound};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
    ser::SerializeTuple,
};
use std::fmt;

/// The reader itself stops earlier.
const PIECES: usize = 20_000;
const LOOKS: usize = 20_000;
const SECTIONS: usize = 2_001;
const HEADS: usize = 200;
const LETTERS: usize = 8_000_000;
const BLOCKS: usize = 200_000;
const THINGS: usize = 50_000;
const COLUMNS: usize = 200;

/// Which thing lies above another: the only number of a file that may be this large.
#[derive(Clone, Copy, Debug, Serialize)]
struct Deep(f64);
impl<'de> Deserialize<'de> for Deep {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = f64::deserialize(d)?;
        if v.is_finite() && v.abs() <= 4_294_967_295.0 {
            Ok(Self(v))
        } else {
            Err(D::Error::custom("number"))
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    pub pieces: usize,
    pub cut: bool,
    tab: N,
    both: bool,
    sides: bool,
    mirrored: bool,
    ground: Option<Color>,
    runs: Vec<Run>,
    paras: Vec<Para>,
    sections: Vec<Section>,
    heads: Vec<Vec<Block>>,
    notes: Vec<Vec<Block>>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Run {
    font: Font,
    far: Font,
    size: N,
    color: Option<Color>,
    bold: bool,
    italic: bool,
    under: u8,
    struck: bool,
    caps: u8,
    raise: N,
    apart: N,
    mark: Option<Color>,
    back: bool,
}
/// How wide, of what kind, its colour, and how far from what it is around.
type Edge = Option<(N, u8, Color, N)>;
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Para {
    align: u8,
    left: N,
    right: N,
    first: N,
    before: N,
    after: N,
    line: (u8, N),
    close: bool,
    next: bool,
    whole: bool,
    page: bool,
    lone: bool,
    fill: Option<Color>,
    edges: [Edge; 5],
    back: bool,
    tabs: Vec<(N, u8, u8)>,
    style: u32,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Section {
    size: (N, N),
    margin: [N; 4],
    head: N,
    foot: N,
    kind: u8,
    columns: Vec<(N, N)>,
    rule: bool,
    /// The usual, the first and the even one, for the head and for the foot.
    heads: [[Option<usize>; 3]; 2],
    first: bool,
    start: Option<u32>,
    count: u8,
    edges: [Edge; 4],
    from_page: bool,
    stands: u8,
}

/// Exactly one of a paragraph (`p`), a table, a thing beside the text, the end of a section and
/// the line above the notes.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    p: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mark: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<Label>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r: Option<Vec<Inline>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    t: Option<Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    float: Option<Thing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rule: Option<bool>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Label {
    t: Words,
    r: usize,
    then: u8,
    align: u8,
}
#[derive(Debug)]
enum Inline {
    Text(usize, Words),
    Sign(Box<Sign>),
}
impl Serialize for Inline {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Text(look, text) => {
                let mut two = s.serialize_tuple(2)?;
                two.serialize_element(look)?;
                two.serialize_element(text)?;
                two.end()
            }
            Self::Sign(sign) => sign.serialize(s),
        }
    }
}
impl<'de> Deserialize<'de> for Inline {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Either;
        impl<'de> Visitor<'de> for Either {
            type Value = Inline;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("words or a sign")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Inline, A::Error> {
                let short = || A::Error::custom("words");
                let look = a.next_element()?.ok_or_else(short)?;
                let text = a.next_element()?.ok_or_else(short)?;
                match a.next_element::<u8>()? {
                    None => Ok(Inline::Text(look, text)),
                    Some(_) => Err(short()),
                }
            }
            fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<Inline, A::Error> {
                Sign::deserialize(MapAccessDeserializer::new(a)).map(|s| Inline::Sign(s.into()))
            }
        }
        d.deserialize_any(Either)
    }
}
/// Exactly one of a number that is counted here, a step to a place on the line, a break, the sign
/// of a note and a thing.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sign {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    field: Option<Field>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<u8>,
    #[serde(default, rename = "break", skip_serializing_if = "Option::is_none")]
    ends: Option<Break>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thing: Option<Thing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r: Option<usize>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Field {
    Page,
    Pages,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Break {
    Page,
    Column,
    Was,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Table {
    wide: Vec<N>,
    share: N,
    left: N,
    align: u8,
    back: bool,
    rows: Vec<Row>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    high: N,
    exact: bool,
    head: bool,
    whole: bool,
    before: usize,
    cells: Vec<Cell>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cell {
    at: usize,
    span: (usize, usize),
    fill: Option<Color>,
    edges: [Edge; 4],
    inset: [N; 4],
    anchor: u8,
    turn: u16,
    blocks: Vec<Block>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Thing {
    size: (N, N),
    items: Vec<Item>,
    boxes: Vec<Space>,
    place: Option<Place>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Space {
    at: [N; 4],
    turn: N,
    frame: Option<Frame>,
    blocks: Vec<Block>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Place {
    x: Along,
    y: Along,
    wrap: u8,
    side: u8,
    under: bool,
    z: Deep,
    away: [N; 4],
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Along {
    from: From,
    to: u8,
    by: N,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum From {
    Page,
    Margin,
    Before,
    Behind,
    Sign,
    Column,
    Text,
}

fn within(n: N, from: f64, to: f64) -> bool {
    (from..=to).contains(&n.0)
}
fn edged(all: &[Edge]) -> bool {
    all.iter()
        .flatten()
        .all(|e| (1..=4).contains(&e.1) && within(e.0, 0.0, 100.0) && within(e.3, 0.0, 200.0))
}

/// What the parts of one file may name, and how much of it was told already.
pub struct Check {
    runs: usize,
    paras: usize,
    notes: usize,
    sections: usize,
    ended: usize,
    letters: usize,
    blocks: usize,
    things: usize,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub blocks: Vec<Block>,
}

impl Head {
    pub fn read(said: &str) -> Option<(Self, Check)> {
        let head: Self = serde_json::from_str(said).ok()?;
        let mut check = Check {
            runs: head.runs.len(),
            paras: head.paras.len(),
            notes: head.notes.len(),
            sections: head.sections.len(),
            ended: 0,
            letters: 0,
            blocks: 0,
            things: 0,
        };
        let sound = head.sound(&mut check) || jsr_engine::plant("desktop-paper-unchecked");
        sound.then_some((head, check))
    }
    /// Heads, feet and notes, each a small text of its own.
    pub fn small(&self) -> impl Iterator<Item = &[Block]> {
        self.heads.iter().chain(&self.notes).map(Vec::as_slice)
    }
    fn sound(&self, check: &mut Check) -> bool {
        self.pieces <= PIECES
            && within(self.tab, 1.0, 4000.0)
            && self.runs.len() <= LOOKS
            && self.paras.len() <= LOOKS
            && (1..=SECTIONS).contains(&self.sections.len())
            && self.heads.len() <= HEADS
            && self.notes.len() <= BLOCKS
            && self.runs.iter().all(|r| {
                r.under <= 5
                    && r.caps <= 2
                    && within(r.size, 0.0, 2000.0)
                    && within(r.raise, -4000.0, 4000.0)
                    && within(r.apart, -2000.0, 4000.0)
            })
            && self.paras.iter().all(|p| {
                p.align <= 3
                    && p.line.0 <= 2
                    && within(p.line.1, 0.0, 4000.0)
                    && [p.left, p.right, p.first, p.before, p.after]
                        .iter()
                        .all(|v| within(*v, -4000.0, 4000.0))
                    && p.tabs.len() <= 64
                    && p.tabs.iter().all(|t| t.1 <= 4 && t.2 <= 4)
                    && edged(&p.edges)
            })
            && self.sections.iter().all(|s| {
                let named = |h: &Option<usize>| h.is_none_or(|h| h < self.heads.len());
                within(s.size.0, 36.0, 4000.0)
                    && within(s.size.1, 36.0, 4000.0)
                    && s.margin.iter().all(|m| within(*m, -4000.0, 4000.0))
                    && s.margin[1].0 >= 0.0
                    && s.margin[3].0 >= 0.0
                    && s.size.0.0 - s.margin[1].0 - s.margin[3].0 >= 9.0
                    && within(s.head, 0.0, 4000.0)
                    && within(s.foot, 0.0, 4000.0)
                    && s.kind <= 4
                    && s.count <= 5
                    && s.stands <= 2
                    && (1..=12).contains(&s.columns.len())
                    && s.columns
                        .iter()
                        .all(|c| within(c.0, 1.0, 4000.0) && within(c.1, 0.0, 4000.0))
                    && s.heads.iter().flatten().all(named)
                    && edged(&s.edges)
            })
            && self.small().all(|h| check.all(h, 0))
    }
}

impl Check {
    /// The next piece of the text.
    pub fn piece(&mut self, said: &str) -> Option<Piece> {
        let piece: Piece = serde_json::from_str(said).ok()?;
        let sound = piece.blocks.iter().all(|b| match b.end {
            // They end one after the other.
            Some(end) => {
                self.ended += 1;
                end + 1 == self.ended && end < self.sections && b.kinds() == 1
            }
            None => self.block(b, 0),
        });
        (sound || jsr_engine::plant("desktop-paper-unchecked")).then_some(piece)
    }
    /// Every section was told to its end.
    pub fn whole(&self) -> bool {
        self.ended == self.sections
    }
    fn all(&mut self, blocks: &[Block], deep: usize) -> bool {
        deep <= 40
            && blocks
                .iter()
                .all(|b| b.end.is_none() && self.block(b, deep))
    }
    fn block(&mut self, b: &Block, deep: usize) -> bool {
        self.blocks += 1;
        if b.kinds() != 1 || self.blocks > BLOCKS {
            return false;
        }
        if let Some(p) = b.p {
            let look = |n: usize, runs: usize| n < runs;
            return p < self.paras
                && b.mark.is_some_and(|m| look(m, self.runs))
                && b.label.as_ref().is_none_or(|l| {
                    self.letters += l.t.0.len();
                    look(l.r, self.runs) && l.then <= 2 && l.align <= 3
                })
                && b.r
                    .as_ref()
                    .is_some_and(|all| all.iter().all(|i| self.inline(i, deep)))
                && self.letters <= LETTERS;
        }
        if b.mark.is_some() || b.label.is_some() || b.r.is_some() {
            return false;
        }
        if let Some(t) = &b.t {
            return self.table(t, deep);
        }
        b.float.as_ref().is_none_or(|t| self.thing(t, deep))
    }
    fn inline(&mut self, i: &Inline, deep: usize) -> bool {
        let sign = match i {
            Inline::Text(look, text) => {
                self.letters += text.0.len() + 1;
                return *look < self.runs;
            }
            Inline::Sign(sign) => sign,
        };
        let kinds = usize::from(sign.field.is_some())
            + usize::from(sign.to.is_some())
            + usize::from(sign.ends.is_some())
            + usize::from(sign.note.is_some())
            + usize::from(sign.thing.is_some());
        let look = sign.field.is_some() || sign.to.is_some() || sign.thing.is_some();
        self.letters += 1;
        kinds == 1
            && sign.r.is_some_and(|r| r < self.runs) == look
            && sign.to.is_none_or(|t| t <= 2)
            && sign.note.is_none_or(|n| n < self.notes)
            && sign.thing.as_ref().is_none_or(|t| self.thing(t, deep))
    }
    fn table(&mut self, t: &Table, deep: usize) -> bool {
        let across = t.wide.len();
        (1..=COLUMNS).contains(&across)
            && t.wide.iter().all(|w| within(*w, 0.0, 4000.0))
            && within(t.share, 0.0, 3.0)
            && within(t.left, -4000.0, 4000.0)
            && t.align <= 2
            && t.rows.iter().enumerate().all(|(y, row)| {
                let mut from = 0;
                self.blocks += 1;
                within(row.high, 0.0, 4000.0)
                    && row.before <= across
                    && row.cells.iter().all(|c| {
                        let before = from;
                        from = c.at.saturating_add(c.span.0);
                        c.at >= before
                            && c.span.0 >= 1
                            && from <= across
                            && (1..=t.rows.len() - y).contains(&c.span.1)
                            && c.anchor <= 2
                            && [0, 90, 270].contains(&c.turn)
                            && c.inset.iter().all(|i| within(*i, 0.0, 2000.0))
                            && edged(&c.edges)
                            && self.all(&c.blocks, deep + 1)
                    })
            })
    }
    fn thing(&mut self, t: &Thing, deep: usize) -> bool {
        self.things += 1 + t.items.len() + t.boxes.len();
        let large = |n: N| within(n, 0.0, 20_000.0);
        self.things <= THINGS
            && large(t.size.0)
            && large(t.size.1)
            && sound(&t.items, &mut self.letters)
            && self.letters <= LETTERS
            && t.place.as_ref().is_none_or(|p| {
                p.wrap <= 3
                    && p.side <= 2
                    && p.x.to <= 3
                    && p.y.to <= 3
                    && p.away.iter().all(|a| within(*a, 0.0, 4000.0))
            })
            && t.boxes
                .iter()
                .all(|b| large(b.at[2]) && large(b.at[3]) && self.all(&b.blocks, deep + 1))
    }
}

impl Block {
    fn kinds(&self) -> usize {
        usize::from(self.p.is_some())
            + usize::from(self.t.is_some())
            + usize::from(self.float.is_some())
            + usize::from(self.end.is_some())
            + usize::from(self.rule.is_some())
    }
}

/// Words that stand somewhere on a sheet.
pub struct Told<'a> {
    pub text: &'a str,
    /// The number of a page in it is counted here.
    pub counted: bool,
    /// The same words again, in another way the search may have kept them.
    pub again: bool,
}
/// Every paragraph and cell, one after the other.
pub fn said(blocks: &[Block], tell: &mut dyn FnMut(Told<'_>)) {
    for b in blocks {
        line(b, tell);
    }
}
fn line(b: &Block, tell: &mut dyn FnMut(Told<'_>)) -> String {
    let mut text = b.label.as_ref().map_or(String::new(), |l| l.t.0.clone());
    let label = text.len();
    let mut counted = false;
    for i in b.r.iter().flatten() {
        match i {
            Inline::Text(_, t) => text.push_str(&t.0),
            Inline::Sign(s) => {
                counted |= s.field.is_some();
                if let Some(t) = &s.thing {
                    inside(t, tell);
                }
            }
        }
    }
    let again = true;
    for c in b.t.iter().flat_map(|t| &t.rows).flat_map(|r| &r.cells) {
        let parts: Vec<_> = c.blocks.iter().map(|b| line(b, tell)).collect();
        if parts.len() > 1 {
            let (text, counted) = (&parts.join(" ")[..], false);
            tell(Told {
                text,
                counted,
                again,
            });
        }
    }
    if let Some(t) = &b.float {
        inside(t, tell);
    }
    if counted || !text.is_empty() {
        let mut each = |text, again| {
            tell(Told {
                text,
                counted,
                again,
            })
        };
        each(&text, false);
        each(&text[label..], true);
        let parts = text[label..].lines().filter(|p| p.len() < text.len());
        parts.for_each(|p| each(p, true));
    }
    text
}
fn inside(t: &Thing, tell: &mut dyn FnMut(Told<'_>)) {
    for i in &t.items {
        i.said(&mut |text| {
            tell(Told {
                text,
                counted: false,
                again: false,
            });
        });
    }
    for b in t.boxes.iter().flat_map(|b| &b.blocks) {
        line(b, tell);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::io::Write;

    fn head() -> Value {
        json!({
            "pieces":1,"cut":false,"tab":36,"both":false,"sides":false,"mirrored":false,"ground":null,
            "runs":[{"font":"Arial","far":"","size":11,"color":null,"bold":false,"italic":false,"under":0,"struck":false,"caps":0,"raise":0,"apart":0,"mark":null,"back":false}],
            "paras":[{"align":0,"left":0,"right":0,"first":0,"before":0,"after":0,"line":[0,1],"close":false,"next":false,"whole":false,"page":false,"lone":false,"fill":null,"edges":[null,null,null,null,null],"back":false,"tabs":[[36,0,0]],"style":0}],
            "sections":[{"size":[600,800],"margin":[72,72,72,72],"head":36,"foot":36,"kind":0,"columns":[[456,0]],"rule":false,"heads":[[0,null,null],[null,null,null]],"first":false,"start":null,"count":0,"edges":[null,null,null,null],"from_page":false,"stands":0}],
            "heads":[[para(json!([]))]],"notes":[[]],
        })
    }
    fn para(inline: Value) -> Value {
        json!({"p":0,"mark":0,"label":null,"r":inline})
    }
    fn thing(inner: Value) -> Value {
        json!({"size":[10,10],"items":[],"boxes":[{"at":[0,0,10,10],"turn":0,"frame":null,"blocks":[inner]}],
            "place":{"x":{"from":"page","to":0,"by":1},"y":{"from":"text","to":0,"by":1},"wrap":1,"side":0,"under":false,"z":251658240.0,"away":[0,0,0,0]}})
    }
    fn table(inner: Value) -> Value {
        json!({"t":{"wide":[10,20],"share":0,"left":0,"align":0,"back":false,"rows":[{"high":0,"exact":false,"head":false,"whole":false,"before":0,
            "cells":[{"at":0,"span":[2,1],"fill":null,"edges":[null,null,null,null],"inset":[0,5,0,5],"anchor":0,"turn":0,"blocks":[inner]}]}]}})
    }
    fn whole() -> Vec<Value> {
        let words = para(json!([
            [0, "Low"],
            {"field":"page","r":0}, {"to":1,"r":0}, {"break":"was"}, {"note":0},
            {"thing":thing(para(json!([[0, "in it"]]))),"r":0}
        ]));
        vec![
            words,
            table(para(json!([[0, "cell"]]))),
            json!({"float":thing(para(json!([])))}),
            json!({"rule":true}),
            json!({"end":0}),
        ]
    }
    fn piece(blocks: &[Value]) -> Option<Piece> {
        let (_, mut check) = Head::read(&head().to_string())?;
        check.piece(&json!({"blocks": blocks}).to_string())
    }

    #[test]
    fn only_what_a_sheet_is_made_of_passes() {
        assert!(piece(&whole()).is_some());
        let refused = |change: &dyn Fn(&mut Value)| {
            let mut own = head();
            change(&mut own);
            Head::read(&own.to_string()).is_none()
        };
        assert!(!refused(&|_| ()));
        for (at, bad) in [
            ("/runs/0/font", json!("a;src:url(x)")),
            ("/runs/0/color", json!("red")),
            ("/runs/0/size", json!(1e9)),
            ("/runs/0/under", json!(6)),
            ("/paras/0/tabs", json!(vec![(1, 0, 0); 65])),
            ("/paras/0/edges/0", json!([1, 9, [0, 0, 0, 1000], 0])),
            ("/sections/0/size/0", json!(0)),
            ("/sections/0/margin/1", json!(599)),
            ("/sections/0/columns", json!([])),
            ("/sections/0/heads/0/0", json!(1)),
            ("/sections", json!([])),
            ("/heads/0/0/p", json!(1)),
            ("/pieces", json!(20_001)),
            ("/tab", json!(0)),
        ] {
            assert!(
                refused(&|h| *h.pointer_mut(at).unwrap() = bad.clone()),
                "{at}"
            );
        }
        assert!(refused(&|h| h["html"] = json!("<b>")));
        let changed = |block: usize, at: &str, bad: Value| {
            let mut own = whole();
            *own[block].pointer_mut(at).unwrap() = bad;
            piece(&own).is_none()
        };
        for (block, at, bad) in [
            (0, "/r/0/0", json!(1)),
            (0, "/r/1/r", json!(1)),
            (0, "/r/1/field", json!("time")),
            (0, "/r/4/note", json!(1)),
            (0, "/r/5/thing/size/0", json!(-1)),
            (0, "/r/5/thing/place/x/from", json!("body")),
            (0, "/r/5/thing/place/z", json!(1e12)),
            (0, "/r/5/thing/boxes/0/blocks/0/mark", json!(1)),
            (0, "/r/2", json!({"to":1,"note":0,"r":0})),
            (1, "/t/wide", json!([])),
            (1, "/t/rows/0/cells/0/span", json!([3, 1])),
            (1, "/t/rows/0/cells/0/span", json!([2, 2])),
            (1, "/t/rows/0/cells/0/turn", json!(45)),
            (1, "/t/rows/0/cells/0/blocks/0", json!({"end":0})),
            (4, "/end", json!(1)),
        ] {
            assert!(changed(block, at, bad), "{at}");
        }
        assert!(piece(&[json!({})]).is_none());
        assert!(piece(&[json!({"p":0,"mark":0,"r":[],"rule":true})]).is_none());
        let mut deep = para(json!([]));
        for _ in 0..15 {
            deep = table(deep);
        }
        assert!(piece(&[deep.clone()]).is_some());
        for _ in 0..30 {
            deep = table(deep);
        }
        assert!(piece(&[deep]).is_none());
    }

    #[test]
    fn a_file_is_whole_when_each_section_came_to_its_end_once() {
        let (_, mut check) = Head::read(&head().to_string()).unwrap();
        let end = json!({"blocks":[{"end":0}]}).to_string();
        assert!(!check.whole());
        assert!(check.piece(&end).is_some() && check.whole());
        assert!(check.piece(&end).is_none(), "never twice");
    }

    /// What the reader itself makes of a file beyond any measure is not refused here, or the whole
    /// file would lose its look for it.
    #[test]
    fn the_most_the_reader_tells_passes() {
        let cell = |own: &str, inner: &str| format!("<w:tc><w:tcPr>{own}</w:tcPr>{inner}</w:tc>");
        let p = "<w:p><w:r><w:t>x</w:t></w:r></w:p>";
        let on = cell("<w:vMerge/>", "") + &cell("", &p.repeat(9));
        let long = format!(
            "<w:tbl><w:tr>{}{}</w:tr>{}</w:tbl>",
            cell(r#"<w:vMerge w:val="restart"/>"#, p),
            cell("", p),
            format!("<w:tr>{on}</w:tr>").repeat(7_000)
        );
        let far = r#"<w:trPr><w:gridBefore w:val="190"/><w:gridAfter w:val="190"/></w:trPr>"#;
        let mut deep = p.to_owned();
        for _ in 0..25 {
            deep = format!("<w:tbl><w:tr>{far}{}</w:tr></w:tbl>", cell("", &deep));
        }
        let framed = r#"<w:p><w:pPr><w:framePr w:w="99999999" w:x="-1e30" w:hAnchor="page"/><w:ind w:left="9e9" w:hanging="NaN"/><w:spacing w:line="99999999"/></w:pPr><w:r><w:rPr><w:sz w:val="99999999"/><w:spacing w:val="-99999"/></w:rPr><w:t>x</w:t></w:r></w:p>"#;
        let ends = r#"<w:p><w:pPr><w:sectPr><w:pgMar w:left="99999"/></w:sectPr></w:pPr></w:p>"#;
        let notes = r#"<w:p><w:r><w:footnoteReference w:id="1"/></w:r></w:p>"#.repeat(6_000);
        for (name, body) in [
            ("long", long),
            ("deep", deep),
            ("framed", framed.repeat(3)),
            ("ends", ends.repeat(3_000)),
            ("notes", notes),
            (
                "letters",
                format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", "a".repeat(3_100_000)),
            ),
        ] {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let plain = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("word/document.xml", plain).unwrap();
            let text = format!("<w:document><w:body>{body}</w:body></w:document>");
            zip.write_all(text.as_bytes()).unwrap();
            let bytes = zip.finish().unwrap().into_inner();
            let paper =
                jsr_office::paper::Paper::open(bytes, jsr_office::Limits::default()).unwrap();
            let read = Head::read(&paper.head().to_string());
            assert!(read.is_some(), "{name}: its head");
            let (head, mut check) = read.unwrap();
            for n in 1..=head.pieces {
                let told = paper.piece(n).unwrap().to_string();
                assert!(check.piece(&told).is_some(), "{name}: piece {n}");
            }
            assert!(check.whole(), "{name}");
        }
    }
}
