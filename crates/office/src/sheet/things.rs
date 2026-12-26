//! What lies on the cells of a worksheet: pictures, text boxes, shapes and charts (ECMA-376 Part 1,
//! 20.5). Each is one small slide of its own, as large as the place it has on the sheet.
use crate::package::{Package, Rel};
use crate::readers::load;
use crate::shapes::layer::{Layer, Making};
use crate::shapes::paint::Look;
use crate::shapes::rounded;
use crate::shapes::store::{Part, Store};
use crate::shapes::tree::Node;
use crate::{Error, Limits};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::rc::Rc;
use std::time::Instant;

/// Most things on all sheets of a workbook, and characters of the parts that say where they stand.
pub const MAX_THINGS: usize = 2_000;
const LONG: usize = 24_000_000;
/// Longest side of a thing in points.
pub const LARGEST: f64 = 100_000.0;

/// A cell, both numbers from 1, and how far into it, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Corner {
    pub row: u32,
    pub column: u32,
    pub down: f64,
    pub right: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum End {
    Corner(Corner),
    /// Width and height.
    Size(f64, f64),
}

pub(crate) struct OnSheets {
    store: Store,
    main: String,
    all: Vec<Rc<Part>>,
    sizes: Vec<(f64, f64)>,
    usual: Node,
    left: usize,
}

/// What Excel gives letters in a shape that say nothing of themselves.
const USUAL: &str =
    r#"<l><lvl1pPr><defRPr sz="1100"><latin typeface="+mn-lt"/></defRPr></lvl1pPr></l>"#;

impl OnSheets {
    pub fn open(bytes: Vec<u8>, limits: Limits) -> Result<Self, Error> {
        let mut pkg = Package::open(Cursor::new(bytes), &limits)?;
        let main = pkg.main("xl/workbook.xml")?;
        Ok(Self {
            usual: Node::read(USUAL, &limits)?,
            store: Store::new(pkg, limits),
            main,
            all: Vec::new(),
            sizes: Vec::new(),
            left: LONG,
        })
    }

    /// For a workbook that is no package.
    pub fn older(limits: Limits) -> Result<Self, Error> {
        // The end of an archive with nothing in it.
        let mut empty = b"PK\x05\x06".to_vec();
        empty.resize(22, 0);
        Self::open(empty, limits)
    }
    /// The bytes of a picture that things name by this name.
    pub fn give(&mut self, name: String, bytes: Vec<u8>) {
        self.store.given.insert(name, bytes);
    }
    /// A chart, and the name things name it by.
    pub fn draw(&mut self, tree: Node) -> String {
        let name = format!("given/{}.chart", self.store.parts.len());
        let part = Part {
            tree,
            links: Vec::new(),
        };
        self.store.parts.insert(name.clone(), Rc::new(part));
        name
    }
    /// The size of a picture in points, as it says itself.
    pub fn natural(&mut self, part: &str) -> Option<(f64, f64)> {
        sized(&self.store.bytes(part).ok()??)
    }
    /// One more thing, told as Excel tells it. None once there are too many.
    pub fn lay(&mut self, shapes: Vec<Node>, links: Vec<Rel>) -> Option<()> {
        if self.all.len() >= MAX_THINGS && !crate::hidden::plant("sheet-things-unbounded") {
            return None;
        }
        let tree = Node::made("anchor", shapes);
        self.all.push(Rc::new(Part { tree, links }));
        self.sizes.push((0.0, 0.0));
        Some(())
    }

    /// Where the things of one drawing part stand. Their numbers go on from those before.
    pub fn stand(&mut self, part: &str) -> Vec<(Corner, End)> {
        let Ok(xml) = load(&mut self.store.pkg, part) else {
            return Vec::new();
        };
        let Some(left) = self.left.checked_sub(xml.len()) else {
            return Vec::new();
        };
        self.left = left;
        let Ok(tree) = Node::read(&xml, &self.store.limits) else {
            return Vec::new();
        };
        let links = self.store.pkg.rels(part).unwrap_or_default();
        let mut stand = Vec::new();
        // What a newer Excel knows of stands within the one way that was kept of several.
        let anchors = tree.kids.into_iter().flat_map(|k| match &*k.name {
            "AlternateContent" => k.kids.into_iter().flat_map(|way| way.kids).collect(),
            _ => vec![k],
        });
        for anchor in anchors {
            let Some(place) = place(&anchor) else {
                continue;
            };
            let mut tree = anchor;
            tree.kids
                .retain(|k| !matches!(&*k.name, "from" | "to" | "ext" | "pos" | "clientData"));
            let mut named = HashSet::new();
            tree.links(&mut named);
            let diagram = tree.deep("relIds").is_some();
            let links = links.iter().filter(|r| {
                // The drawing of a diagram is named nowhere but beside its data.
                named.contains(&*r.id) || diagram && r.kind.ends_with("/diagramDrawing")
            });
            let links = links.cloned().collect();
            if self.lay(tree.kids, links).is_none() {
                break;
            }
            stand.push(place);
        }
        stand
    }
    /// How large a thing is, from 0, once the widths under it are known.
    pub fn sized(&mut self, number: usize, size: (f64, f64)) {
        if let Some(own) = self.sizes.get_mut(number) {
            *own = (size.0.clamp(0.0, LARGEST), size.1.clamp(0.0, LARGEST));
        }
    }

    /// Everything one thing shows, by its number from 1, in the form of a slide.
    pub fn one(&mut self, number: usize, until: Option<Instant>) -> Result<Value, Error> {
        self.store.limits.deadline = until;
        self.store.pkg.again(until);
        let missing = || Error::TooLarge("thing number");
        let n = number.checked_sub(1).ok_or_else(missing)?;
        let own = self.all.get(n).ok_or_else(missing)?.clone();
        let size = self.sizes[n];
        let mut tree = own.tree.clone();
        for shape in &mut tree.kids {
            fitted(shape, size);
        }
        let part = Part {
            tree,
            links: own.links.clone(),
        };
        let main = self.store.shared(&self.main);
        let theme = self.store.theme(main.as_ref());
        let drawings = self.store.drawings(&part);
        let mut metafiles = HashMap::new();
        self.store.metafiles(&part, &mut metafiles)?;
        let mut making = Making::new(&mut self.store, metafiles, drawings);
        // A workbook doesn't say which colour is the ground and which the letters: it is always so.
        let map = [
            ("bg1", "lt1"),
            ("tx1", "dk1"),
            ("bg2", "lt2"),
            ("tx2", "dk2"),
        ];
        let map = map.map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        let layer = Layer {
            part: &part,
            look: Look {
                theme: &theme,
                map: &map,
            },
            behind: Vec::new(),
            styles: None,
            defaults: Some(&self.usual),
            tables: None,
            number: 0,
        };
        layer.all(&part.tree.kids, false, &mut making);
        let cut = making.cut || making.letters == 0;
        let items = std::mem::take(&mut making.items);
        // Without any extent nothing could be measured by it.
        let side = |v: f64| rounded(v.max(1.0));
        Ok(json!({
            "size": [side(size.0), side(size.1)], "ground": null, "items": items, "cut": cut,
            "hidden": false, "notes": [],
        }))
    }
    pub fn picture(&mut self, number: usize, until: Option<Instant>) -> Result<Vec<u8>, Error> {
        self.store.picture(number, until)
    }
}

/// Points of a PNG or JPEG file: its dots, and how many of them are an inch.
fn sized(bytes: &[u8]) -> Option<(f64, f64)> {
    let two = |at: usize| {
        Some(f64::from(u16::from_be_bytes([
            *bytes.get(at)?,
            *bytes.get(at + 1)?,
        ])))
    };
    let four = |at: usize| Some(two(at)? * 65_536.0 + two(at + 2)?);
    let sound = |w: f64, h: f64, x: f64, y: f64| {
        let dots = |n: f64| if n >= 10.0 { n } else { 96.0 };
        (w > 0.0 && h > 0.0).then(|| (w * 72.0 / dots(x), h * 72.0 / dots(y)))
    };
    if bytes.starts_with(b"\x89PNG") {
        let (w, h, mut at, mut dots) = (four(16)?, four(20)?, 33, (0.0, 0.0));
        for _ in 0..20 {
            match bytes.get(at + 4..at + 8) {
                Some(b"pHYs") if bytes.get(at + 16) == Some(&1) => {
                    dots = (four(at + 8)? * 0.0254, four(at + 12)? * 0.0254);
                }
                Some(b"IDAT") | None => break,
                Some(_) => {}
            }
            at = at.checked_add(12 + four(at)? as usize)?;
        }
        return sound(w, h, dots.0, dots.1);
    }
    let (mut at, mut dots) = (2, (0.0, 0.0));
    for _ in 0..200 {
        if !bytes.starts_with(&[0xff, 0xd8]) || *bytes.get(at)? != 0xff {
            return None;
        }
        match *bytes.get(at + 1)? {
            0xe0 if bytes.get(at + 4..at + 8) == Some(b"JFIF") => {
                let unit = match bytes.get(at + 11)? {
                    1 => 1.0,
                    2 => 2.54,
                    _ => 0.0,
                };
                dots = (two(at + 12)? * unit, two(at + 14)? * unit);
            }
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return sound(two(at + 7)?, two(at + 5)?, dots.0, dots.1);
            }
            _ => {}
        }
        at += 2 + two(at + 2)? as usize;
    }
    None
}

fn place(anchor: &Node) -> Option<(Corner, End)> {
    let corner = |name| {
        let own = anchor.kid(name)?;
        let number = |k| own.kid(k)?.text.trim().parse::<i64>().ok();
        let place = |k, most| {
            let n = u32::try_from(number(k)?).ok()?.checked_add(1)?;
            (n <= most).then_some(n)
        };
        let into = |k| number(k).map_or(0.0, |v| v.clamp(0, 1_270_000_000) as f64 / 12_700.0);
        Some(Corner {
            row: place("row", super::MAX_ROWS)?,
            column: place("col", super::MAX_COLUMNS)?,
            down: into("rowOff"),
            right: into("colOff"),
        })
    };
    let size = || {
        let ext = anchor.kid("ext")?;
        let side = |k| Some(ext.pt(k)?.clamp(0.0, LARGEST));
        Some(End::Size(side("cx")?, side("cy")?))
    };
    match &*anchor.name {
        "twoCellAnchor" => Some((corner("from")?, End::Corner(corner("to")?))),
        "oneCellAnchor" => Some((corner("from")?, size()?)),
        "absoluteAnchor" => {
            let pos = anchor.kid("pos");
            let side = |k| pos.and_then(|p| p.pt(k)).unwrap_or(0.0).clamp(0.0, LARGEST);
            let from = Corner {
                row: 1,
                column: 1,
                down: side("y"),
                right: side("x"),
            };
            Some((from, size()?))
        }
        _ => None,
    }
}

/// Gives a shape the place its anchor has. What it says of its own is from when it was last moved
/// by hand, and for a chart it is often nothing.
fn fitted(shape: &mut Node, size: (f64, f64)) {
    if crate::hidden::plant("sheet-thing-keeps-its-own-place") {
        return;
    }
    let holder = match &*shape.name {
        "AlternateContent" => {
            let ways = shape.kids.iter_mut().flat_map(|way| &mut way.kids);
            return ways.for_each(|k| fitted(k, size));
        }
        "graphicFrame" => Some(shape),
        "grpSp" => shape.kids.iter_mut().find(|k| &*k.name == "grpSpPr"),
        _ => shape.kids.iter_mut().find(|k| &*k.name == "spPr"),
    };
    let Some(holder) = holder else { return };
    let at = holder.kids.iter().position(|k| &*k.name == "xfrm");
    let mut own = at.map_or_else(
        || Node::made("xfrm", Vec::new()),
        |at| holder.kids.remove(at),
    );
    // Lying on its side, it has the place of what is seen of it.
    let turn = own.n("rot").unwrap_or(0.0) / 60_000.0;
    let lying = (45.0..135.0).contains(&turn.rem_euclid(180.0));
    let (w, h) = if lying { (size.1, size.0) } else { size };
    let (x, y) = ((size.0 - w) / 2.0, (size.1 - h) / 2.0);
    for (old, inner) in [("off", "chOff"), ("ext", "chExt")] {
        if let Some(at) = own.kids.iter().position(|k| &*k.name == old) {
            let mut was = own.kids.remove(at);
            if own.kid(inner).is_none() {
                was.name = inner.into();
                own.kids.push(was);
            }
        }
    }
    let off = Node::made("off", Vec::new());
    own.kids
        .push(off.with("x", &Node::long(x)).with("y", &Node::long(y)));
    let ext = Node::made("ext", Vec::new());
    own.kids
        .push(ext.with("cx", &Node::long(w)).with("cy", &Node::long(h)));
    holder.kids.push(own);
}
