//! What a Word file looks like on paper, for a view of it: its sheets with their margins, heads
//! and feet, and the paragraphs, tables, pictures and shapes that run through them, each with its
//! look resolved through styles, lists and theme (ECMA-376 Part 1, 17). Where a line or a page
//! ends is not decided here: that needs the letters of a font. What leaves is numbers, colours,
//! words and the numbers of pictures.
mod board;
mod flow;
mod look;
mod old;
mod styles;
mod table;
mod thing;

use crate::hidden::plant;
use crate::package::Package;
use crate::readers::load;
use crate::shapes::paint::{Look, Theme, told};
use crate::shapes::tree::Node;
use crate::shapes::{
    rounded,
    store::{Part, Store},
};
use crate::{Error, Limits};
use board::{Board, Room};
use flow::{Around, Common, Walk, counted};
use look::{child, edge, edge_told, long, on, word};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::time::Instant;
use styles::{Settings, Sheet};

/// Besides the last, which needs no mark of its own.
const SECTIONS: usize = 2_000;
/// Heads and feet of different kind in one file.
const HEADS: usize = 200;
/// Blocks and letters of one piece of the answer.
const PIECE: usize = 400;
const HEAVY: usize = 600_000;

pub struct Paper {
    store: Store,
    head: Value,
    pieces: Vec<Value>,
}

impl Paper {
    pub fn open(bytes: Vec<u8>, limits: Limits) -> Result<Self, Error> {
        if bytes.len() as u64 > limits.max_input_bytes {
            return Err(Error::TooLarge("input file size"));
        }
        let pkg = Package::open(Cursor::new(bytes), &limits)?;
        let mut store = Store::new(pkg, limits);
        let main = store.pkg.main("word/document.xml")?;
        let part = Part {
            tree: Node::default(),
            links: store.pkg.rels(&main)?,
        };
        let theme = {
            let name = part.of_kind("/theme").map(str::to_owned);
            name.and_then(|n| store.part(&n).ok())
                .map_or_else(Theme::default, |p| Theme::read(&p.tree))
        };
        let of = |store: &mut Store, kind: &str| {
            let name = part.of_kind(kind)?.to_owned();
            store.part(&name).ok()
        };
        let settings = Settings::read(of(&mut store, "/settings").as_ref().map(|p| &p.tree));
        let map = settings.map.clone();
        let look = Look {
            theme: &theme,
            map: &map,
        };
        let mut sheet = Sheet::default();
        if let Some(p) = of(&mut store, "/styles") {
            sheet.styles(&p.tree, &look);
        }
        if let Some(name) = part.of_kind("/numbering").map(str::to_owned)
            && let Ok(Some(xml)) = store.pkg.part(&name)
        {
            if let Ok(tree) = Node::read(&xml, &store.limits) {
                sheet.lists(&tree, &look);
            }
            sheet.counting =
                crate::styles::parse_numbering(&xml, &store.limits).unwrap_or_default();
        }
        let mut common = Common::new(sheet, settings);
        let mut making = Making {
            store: &mut store,
            theme: &theme,
            map: &map,
            room: Room::default(),
        };
        let (mut blocks, sections, ground) = making.body(&main, &part, &mut common)?;
        let notes = making.notes(&part, &mut common, &mut blocks);
        let (sections, heads) = making.sections(&sections, &part, &mut common);
        let pieces = pieces(blocks);
        let head = json!({
            "pieces": pieces.len(),
            "cut": common.cut,
            "tab": rounded(common.settings.tab),
            "both": common.settings.both,
            "sides": common.settings.sides,
            "mirrored": common.settings.mirrored,
            "ground": ground.filter(|_| common.settings.ground),
            "runs": common.runs.all,
            "paras": common.paras.all,
            "sections": sections,
            "heads": heads,
            "notes": notes,
        });
        store.pkg.again(None);
        Ok(Self {
            store,
            head,
            pieces,
        })
    }
    /// Its sheets, looks, heads and notes, and in how many pieces its text comes.
    pub fn head(&self) -> &Value {
        &self.head
    }
    /// One piece of its text, by its number from 1.
    pub fn piece(&self, number: usize) -> Option<&Value> {
        self.pieces.get(number.checked_sub(1)?)
    }
    /// The bytes of a picture by the number it was named with.
    pub fn picture(&mut self, number: usize, until: Option<Instant>) -> Result<Vec<u8>, Error> {
        self.store.picture(number, until)
    }
}

fn pieces(blocks: Vec<Value>) -> Vec<Value> {
    let mut all = Vec::new();
    let mut open = Vec::new();
    let mut weight = 0;
    for b in blocks {
        weight += size(&b);
        open.push(b);
        if open.len() >= PIECE || weight > HEAVY {
            all.push(json!({"blocks": std::mem::take(&mut open)}));
            weight = 0;
        }
    }
    if !open.is_empty() || all.is_empty() {
        all.push(json!({"blocks": open}));
    }
    all
}
/// About how long it is when it is written down.
fn size(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.iter().map(size).sum::<usize>() + 2,
        Value::Object(o) => o.values().map(|v| size(v) + 8).sum::<usize>() + 2,
        Value::String(s) => s.len() + 3,
        _ => 5,
    }
}

type Body = (Vec<Value>, Vec<Node>, Option<Value>);

struct Making<'a> {
    store: &'a mut Store,
    theme: &'a Theme,
    map: &'a HashMap<String, String>,
    room: Room,
}
impl Making<'_> {
    fn body(&mut self, main: &str, part: &Part, common: &mut Common) -> Result<Body, Error> {
        let xml = load(&mut self.store.pkg, main)?;
        let limits = self.store.limits.clone();
        let board = Board::new(self.store, part, self.theme, self.map, self.room);
        common.cut |= board.cut;
        let mut walk = Walk::new(common, board, None);
        let around = Around::default();
        let mut blocks = Vec::new();
        let mut ground = None;
        let mut body = 0;
        // Paragraphs in a frame of their own belong together, so they wait for the next one.
        let mut held: Vec<Node> = Vec::new();
        let mut flush = |walk: &mut Walk<'_, '_>, held: &mut Vec<Node>| {
            if !held.is_empty() {
                let made = walk.blocks(&std::mem::take(held), &around);
                blocks.extend(made);
            }
        };
        let read = Node::each(&xml, &limits, 3, &mut |holder, n| {
            if holder == "body" {
                body += 1;
                let framed = n.at(&["pPr", "framePr"]).is_some();
                held.push(n);
                if !framed || held.len() > 200 {
                    flush(&mut walk, &mut held);
                }
            }
            Ok(())
        });
        flush(&mut walk, &mut held);
        self.room = walk.board.room();
        let mut sections = std::mem::take(&mut walk.sections);
        drop(walk);
        let tree = match read {
            Ok(tree) => tree,
            // What was read until then is shown.
            Err(_) if body > 0 && !plant("paper-damage-shows-nothing") => {
                common.cut = true;
                Node::default()
            }
            Err(e) => return Err(e),
        };
        if body == 0 && tree.kid("body").is_none() {
            return Err(Error::Xml("no body".into()));
        }
        if let Some(b) = tree.kid("background") {
            let look = Look {
                theme: self.theme,
                map: self.map,
            };
            ground = look::colored(b, "color", "themeColor", &look).map(told);
        }
        if blocks.last().is_none_or(|b| b.get("end").is_none()) {
            sections.push(Node::default());
            blocks.push(json!({"end": sections.len() - 1}));
        }
        Ok((blocks, sections, ground))
    }

    /// The blocks of a part that is a small document of its own.
    fn small(
        &mut self,
        part: &Part,
        kids: &[Node],
        common: &mut Common,
        note: Option<String>,
    ) -> Vec<Value> {
        let board = Board::new(self.store, part, self.theme, self.map, self.room);
        common.cut |= board.cut;
        let mut walk = Walk::new(common, board, note);
        let around = Around {
            deep: 1,
            ..Around::default()
        };
        let blocks = walk.blocks(kids, &around);
        self.room = walk.board.room();
        blocks
    }

    /// Notes at the foot of a page by their order; those at the end of the file join its text.
    fn notes(&mut self, part: &Part, common: &mut Common, blocks: &mut Vec<Value>) -> Vec<Value> {
        let mut foot = Vec::new();
        for (end, kind) in ["/footnotes", "/endnotes"].into_iter().enumerate() {
            let named = common.notes[end].clone();
            if named.is_empty() || plant("paper-notes-lost") {
                foot.extend(named.iter().filter(|_| end == 0).map(|_| json!([])));
                continue;
            }
            let own = part
                .of_kind(kind)
                .map(str::to_owned)
                .and_then(|n| self.store.part(&n).ok());
            let known: HashMap<&str, &Node> = own.as_ref().map_or_else(HashMap::new, |p| {
                p.tree
                    .kids
                    .iter()
                    .filter_map(|n| Some((word(n, "id")?, n)))
                    .collect()
            });
            let mut at = 0;
            let mut made = Vec::new();
            for id in &named {
                let free = id.strip_prefix('*');
                at += usize::from(free.is_none());
                let sign = free.is_none().then(|| counted(end == 1, at));
                let node = known.get(free.unwrap_or(id));
                made.push(match (&own, node) {
                    (Some(p), Some(n)) => self.small(p, &n.kids, common, sign),
                    _ => Vec::new(),
                });
            }
            if end == 0 {
                foot.extend(made.into_iter().map(Value::from));
            } else {
                let last = blocks.pop();
                blocks.push(json!({"rule": true}));
                blocks.extend(made.into_iter().flatten());
                blocks.extend(last);
            }
        }
        foot
    }

    /// Every section with its sheet, and the heads and feet they name, each read once.
    fn sections(
        &mut self,
        all: &[Node],
        part: &Part,
        common: &mut Common,
    ) -> (Vec<Value>, Vec<Value>) {
        let mut heads: Vec<Value> = Vec::new();
        let mut read: HashMap<String, Option<usize>> = HashMap::new();
        // A section without a head of its own goes on with that of the one before.
        let mut now: [[Option<usize>; 3]; 2] = [[None; 3]; 2];
        let mut out = Vec::new();
        for s in all {
            for r in &s.kids {
                let foot = match &*r.name {
                    "headerReference" => 0,
                    "footerReference" => 1,
                    _ => continue,
                };
                let at = match word(r, "type") {
                    Some("first") => 1,
                    Some("even") => 2,
                    _ => 0,
                };
                let Some(name) = r.r("id").and_then(|id| part.link(id)).map(str::to_owned) else {
                    continue;
                };
                now[foot][at] = if let Some(known) = read.get(&name) {
                    *known
                } else {
                    let own = (heads.len() < HEADS)
                        .then(|| self.store.part(&name).ok())
                        .flatten();
                    let made = own.map(|p: Rc<Part>| {
                        let blocks = self.small(&p, &p.tree.kids, common, None);
                        heads.push(json!(blocks));
                        heads.len() - 1
                    });
                    read.insert(name, made);
                    made
                };
            }
            let look = Look {
                theme: self.theme,
                map: self.map,
            };
            out.push(section(s, now, &look));
        }
        (out, heads)
    }
}

fn section(n: &Node, heads: [[Option<usize>; 3]; 2], look: &Look<'_>) -> Value {
    let size = n.kid("pgSz");
    let measure = |k: &str, or: f64| {
        size.and_then(|s| long(s, k))
            .filter(|v| (36.0..=4000.0).contains(v))
            .unwrap_or(or)
    };
    let (w, h) = (measure("w", 612.0), measure("h", 792.0));
    let margin = n.kid("pgMar");
    let edge_of = |k: &str, or: f64| margin.and_then(|m| long(m, k)).unwrap_or(or).clamp(-h, h);
    let gutter = edge_of("gutter", 0.0).max(0.0);
    let (mut left, mut right) = (
        edge_of("left", 72.0).max(0.0) + gutter,
        edge_of("right", 72.0).max(0.0),
    );
    // Something is left for the words, whatever the file says.
    if left + right > w - 18.0 {
        let by = (w - 18.0) / (left + right);
        (left, right) = (left * by, right * by);
    }
    let room = w - left - right;
    let cols = n.kid("cols");
    let count = cols
        .and_then(|c| word(c, "num")?.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 12);
    let gap = cols
        .and_then(|c| long(c, "space"))
        .unwrap_or(36.0)
        .clamp(0.0, room / count as f64 * 0.8);
    let own: Vec<_> = cols
        .filter(|c| word(c, "equalWidth").is_some_and(|v| matches!(v, "0" | "false" | "off")))
        .into_iter()
        .flat_map(|c| c.all("col"))
        .take(12)
        .filter_map(|c| {
            Some((
                long(c, "w")?.max(9.0),
                long(c, "space").unwrap_or(0.0).max(0.0),
            ))
        })
        .collect();
    let all: f64 = own.iter().map(|(w, g)| w + g).sum();
    let columns: Vec<_> = if own.is_empty() || all > room * 1.2 {
        let wide = (room - gap * (count - 1) as f64) / count as f64;
        vec![(wide, gap); count]
    } else {
        own
    };
    let numbers = n.kid("pgNumType");
    let borders = n.kid("pgBorders");
    let sides = ["top", "right", "bottom", "left"].map(|k| {
        let e = borders.and_then(|b| b.kid(k)).and_then(|e| edge(e, look));
        edge_told(e)
    });
    json!({
        "size": [rounded(w), rounded(h)],
        "margin": [
            rounded(edge_of("top", 72.0)), rounded(right), rounded(edge_of("bottom", 72.0)), rounded(left),
        ],
        "head": rounded(edge_of("header", 36.0).max(0.0)),
        "foot": rounded(edge_of("footer", 36.0).max(0.0)),
        "kind": match child(n, "type") {
            Some("continuous") => 1,
            Some("evenPage") => 2,
            Some("oddPage") => 3,
            Some("nextColumn") => 4,
            _ => 0,
        },
        "columns": columns.iter().map(|(w, g)| [rounded(*w), rounded(*g)]).collect::<Vec<_>>(),
        "rule": cols.and_then(|c| word(c, "sep")).is_some_and(|v| matches!(v, "1" | "true" | "on")),
        "heads": heads,
        "first": n.kid("titlePg").is_some_and(on),
        "start": numbers.and_then(|p| word(p, "start")?.trim().parse::<u32>().ok()).filter(|s| *s < 1_000_000),
        "count": match numbers.and_then(|p| word(p, "fmt")) {
            Some("lowerRoman") => 1,
            Some("upperRoman") => 2,
            Some("lowerLetter") => 3,
            Some("upperLetter") => 4,
            Some("numberInDash") => 5,
            _ => 0,
        },
        "edges": sides,
        "from_page": borders.and_then(|b| word(b, "offsetFrom")) == Some("page"),
        "stands": match child(n, "vAlign") { Some("center") => 1, Some("bottom") => 2, _ => 0 },
    })
}
