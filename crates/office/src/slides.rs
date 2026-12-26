//! What a slide looks like, for a view of it: its shapes, resolved through layout, master and
//! theme (ECMA-376 Part 1, 19), on its ground, and its notes.
use crate::hidden::plant;
use crate::package::Package;
use crate::readers::load;
use crate::shapes::layer::{Layer, Making, drawn};
use crate::shapes::paint::{Fill, Look, told as color};
use crate::shapes::placeholder::{kind_of, placeholder};
use crate::shapes::store::{Part, Store};
use crate::shapes::tree::Node;
use crate::shapes::{rounded, told, words};
use crate::{Error, Limits};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;

/// Letters of what was written about one slide.
const NOTES: usize = 100_000;

pub struct Deck {
    store: Store,
    slides: Vec<Option<String>>,
    size: (f64, f64),
    defaults: Option<Rc<Node>>,
    tables: Option<Rc<Node>>,
}

impl Deck {
    pub fn open(bytes: Vec<u8>, limits: Limits) -> Result<Self, Error> {
        if bytes.len() as u64 > limits.max_input_bytes {
            return Err(Error::TooLarge("input file size"));
        }
        let mut pkg = Package::open(Cursor::new(bytes), &limits)?;
        let mut deck = {
            let main = pkg.main("ppt/presentation.xml")?;
            let links = pkg.rels(&main)?;
            let tree = Node::read(&load(&mut pkg, &main)?, &limits)?;
            let slides = tree.kid("sldIdLst").map_or(&[][..], |l| &l.kids);
            let slides = slides
                .iter()
                .filter(|s| &*s.name == "sldId")
                .map(|s| {
                    let id = s.r("id")?;
                    links
                        .iter()
                        .find(|r| r.id == id && r.kind.ends_with("/slide"))
                        .map(|r| r.target.clone())
                })
                .collect();
            let size = tree
                .kid("sldSz")
                .and_then(|s| Some((s.pt("cx")?, s.pt("cy")?)))
                .filter(|(w, h)| (72.0..=5000.0).contains(w) && (72.0..=5000.0).contains(h))
                .unwrap_or((720.0, 540.0));
            let tables = links
                .iter()
                .find(|r| r.kind.ends_with("/tableStyles"))
                .map(|r| r.target.clone());
            Self {
                slides,
                size,
                defaults: tree.kid("defaultTextStyle").cloned().map(Rc::new),
                tables: tables
                    .and_then(|t| Node::read(&pkg.part(&t).ok()??, &limits).ok())
                    .map(Rc::new),
                store: Store::new(pkg, limits),
            }
        };
        if deck.slides.is_empty() {
            return Err(Error::Xml("no slides".into()));
        }
        deck.store.pkg.again(None);
        Ok(deck)
    }
    pub fn slides(&self) -> usize {
        self.slides.len()
    }
    /// Width and height of every slide in points.
    pub fn size(&self) -> (f64, f64) {
        self.size
    }

    /// What was written about a slide and is not on it: its notes, then its comments.
    fn notes(&mut self, slide: &Part) -> Vec<String> {
        let mut left = NOTES;
        let mut all = Vec::new();
        for kind in ["/notesSlide", "/comments", "/comment"] {
            let named: Vec<_> = slide
                .links
                .iter()
                .filter(|r| r.kind.ends_with(kind))
                .map(|r| r.target.clone())
                .collect();
            for name in named.into_iter().take(20) {
                let Ok(part) = self.store.part(&name) else {
                    continue;
                };
                if kind == "/notesSlide" {
                    let body = part
                        .shapes()
                        .iter()
                        .filter(|s| placeholder(s).is_some_and(|p| kind_of(p) == "body"));
                    for p in body
                        .filter_map(|s| s.kid("txBody"))
                        .flat_map(|b| b.all("p"))
                    {
                        told(&words::letters(p), &mut left, &mut all);
                    }
                } else {
                    for comment in &part.tree.kids {
                        told(&words::letters(comment), &mut left, &mut all);
                    }
                }
            }
        }
        all
    }

    /// The bytes of a picture an earlier slide named by this number.
    pub fn picture(
        &mut self,
        number: usize,
        until: Option<std::time::Instant>,
    ) -> Result<Vec<u8>, Error> {
        self.store.picture(number, until)
    }

    /// Everything one slide shows, by its number from 1.
    pub fn slide(
        &mut self,
        number: usize,
        until: Option<std::time::Instant>,
    ) -> Result<Value, Error> {
        let until = until.filter(|_| !plant("slides-time-ignored"));
        self.store.limits.deadline = until;
        self.store.pkg.again(until);
        let name = number
            .checked_sub(1)
            .and_then(|n| self.slides.get(n))
            .ok_or(Error::TooLarge("slide number"))?
            .clone()
            .ok_or_else(|| Error::Xml("missing slide".into()))?;
        let slide = match self.store.part(&name) {
            // What says too much to be drawn still has its words.
            Err(Error::TooLarge("slide elements")) if !plant("slides-too-long-wordless") => {
                let words = self.store.words(&name)?;
                return Ok(json!({"words": words}));
            }
            slide => slide?,
        };
        let layout = slide
            .of_kind("/slideLayout")
            .map(str::to_owned)
            .and_then(|n| self.store.shared(&n));
        let master = layout
            .as_ref()
            .and_then(|l| l.of_kind("/slideMaster"))
            .map(str::to_owned)
            .and_then(|n| self.store.shared(&n));
        let theme = self.store.theme(master.as_ref());
        let drawings = self.store.drawings(&slide);
        let notes = self.notes(&slide);
        let mut metafiles = HashMap::new();
        for part in [Some(&slide), layout.as_ref(), master.as_ref()]
            .into_iter()
            .flatten()
        {
            self.store.metafiles(part, &mut metafiles)?;
        }
        let maps = [Some(&slide), layout.as_ref(), master.as_ref()]
            .map(|p| p.map_or_else(HashMap::new, |p| color_map(&p.tree)));
        let map = maps
            .iter()
            .find(|m| !m.is_empty())
            .cloned()
            .unwrap_or_default();
        let below = maps[1..]
            .iter()
            .find(|m| !m.is_empty())
            .cloned()
            .unwrap_or_default();
        let defaults = self.defaults.clone();
        let tables = self.tables.clone();
        let mut making = Making {
            unsaid: NOTES,
            ground: (Value::Null, self.size),
            ..Making::new(&mut self.store, metafiles, drawings)
        };
        if plant("slides-words-unbounded") {
            making.letters = usize::MAX;
        }
        let styles = master.as_ref().and_then(|m| m.tree.kid("txStyles"));
        let behind: Vec<&Part> = [layout.as_deref(), master.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let layer = |part, map, behind| Layer {
            part,
            look: Look { theme: &theme, map },
            behind,
            styles,
            defaults: defaults.as_deref(),
            tables: tables.as_deref(),
            number,
        };
        // What stands behind a slide is that of the nearest part that says so.
        let own = layer(&slide, &map, behind.clone());
        let mut ground = ground(&own, &mut making);
        if ground_of(&slide).is_none() {
            let below = |part, making: &mut Making<'_>| {
                self::ground(&layer(part, &below, Vec::new()), making)
            };
            ground = layout
                .as_deref()
                .map_or(Value::Null, |p| below(p, &mut making));
            if ground.is_null() {
                ground = master
                    .as_deref()
                    .map_or(Value::Null, |p| below(p, &mut making));
            }
        }
        making.ground = (ground.clone(), self.size);
        let with_master = |p: &Part| p.tree.on("showMasterSp").unwrap_or(true);
        if let Some(m) = &master {
            let l = layer(m, &below, Vec::new());
            if with_master(&slide) && layout.as_deref().is_none_or(with_master) {
                l.all(m.shapes(), true, &mut making);
            }
        }
        if let Some(p) = &layout {
            let l = layer(p, &below, master.as_deref().into_iter().collect());
            if with_master(&slide) {
                l.all(p.shapes(), true, &mut making);
            }
        }
        own.all(slide.shapes(), false, &mut making);
        let mut items = std::mem::take(&mut making.items);
        let unseen = std::mem::take(&mut making.unseen);
        // A ground that is a drawing lies under everything else.
        let drawing = drawn(&mut ground);
        if !drawing.is_null() {
            items.insert(
                0,
                json!({
                    "at": [0.0, 0.0, rounded(self.size.0), rounded(self.size.1)], "turn": 0.0,
                    "flip": [false, false], "paths": [], "drawing": drawing,
                }),
            );
        }
        let cut = making.cut || making.letters == 0;
        Ok(json!({
            "size": [rounded(self.size.0), rounded(self.size.1)],
            "ground": ground,
            "items": items,
            "cut": cut,
            "hidden": slide.tree.on("show") == Some(false) && !plant("slides-skipped-unsaid"),
            "notes": notes,
            "unseen": unseen,
        }))
    }
}

fn color_map(tree: &Node) -> HashMap<String, String> {
    let map = tree
        .kid("clrMap")
        .or_else(|| tree.at(&["clrMapOvr", "overrideClrMapping"]));
    let keys = [
        "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    map.map_or_else(HashMap::new, |m| {
        keys.iter()
            .filter_map(|k| Some(((*k).to_owned(), m.a(k)?.to_owned())))
            .collect()
    })
}
fn ground_of(part: &Part) -> Option<&Node> {
    part.tree.at(&["cSld", "bg"])
}
fn ground(layer: &Layer<'_>, making: &mut Making<'_>) -> Value {
    let Some(bg) = ground_of(layer.part) else {
        return Value::Null;
    };
    if let Some(own) = bg.kid("bgPr") {
        return layer
            .look
            .fill(own, None)
            .map_or(Value::Null, |f| layer.paint(f, None, making));
    }
    let Some(named) = bg.kid("bgRef") else {
        return Value::Null;
    };
    let own = layer.look.color(named, None);
    let fill = named.n("idx").and_then(|n| layer.look.theme.fill(n));
    match fill.and_then(|f| layer.look.filled(f, own)) {
        // A picture of the theme belongs to the theme's own part.
        Some(Fill::Picture(_)) | None => own.map_or(Value::Null, |c| json!({"color": color(c)})),
        Some(f) => layer.paint(f, None, making),
    }
}
