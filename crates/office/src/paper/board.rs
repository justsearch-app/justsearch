//! The same shapes, pictures and charts where they stand on a page of a Word file. What is written
//! in a shape there is a small document of its own: it is handed back to whoever reads the page.
use crate::shapes::layer::{Layer, Making, Written};
use crate::shapes::paint::{Look, Theme};
use crate::shapes::place::{Group, Place};
use crate::shapes::store::{Part, Store};
use crate::shapes::tree::Node;
use serde_json::Value;
use std::collections::HashMap;

/// Letters and numbers of all drawings of one file.
const LETTERS: usize = 400_000;
const STROKES: usize = 1_000_000;

#[derive(Default)]
pub(crate) struct Shown {
    pub items: Vec<Value>,
    pub written: Vec<Written>,
}

/// One part of a file, for the drawings in it.
pub(crate) struct Board<'a> {
    layer: Layer<'a>,
    making: Making<'a>,
    /// Drawings the file names that are not read for their number or their time.
    pub cut: bool,
}
/// What is left of what all drawings of a file may hold.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    letters: usize,
    strokes: usize,
}
impl Default for Room {
    fn default() -> Self {
        Self {
            letters: LETTERS,
            strokes: STROKES,
        }
    }
}

impl<'a> Board<'a> {
    pub fn new(
        store: &'a mut Store,
        part: &'a Part,
        theme: &'a Theme,
        map: &'a HashMap<String, String>,
        room: Room,
    ) -> Self {
        let drawings = store.drawings(part);
        let mut metafiles = HashMap::new();
        let cut = store.metafiles(part, &mut metafiles).is_err();
        Self {
            layer: Layer {
                part,
                look: Look { theme, map },
                behind: Vec::new(),
                styles: None,
                defaults: None,
                tables: None,
                number: 0,
            },
            making: Making {
                letters: room.letters,
                strokes: room.strokes,
                ..Making::new(store, metafiles, drawings)
            },
            cut,
        }
    }
    pub fn room(&self) -> Room {
        Room {
            letters: self.making.letters,
            strokes: self.making.strokes,
        }
    }
    pub fn look(&self) -> &Look<'a> {
        &self.layer.look
    }
    /// What a `graphicData` holds, as large as the page gives it room for.
    pub fn graphic<'n>(&mut self, data: &'n Node, size: (f64, f64)) -> Shown
    where
        'a: 'n,
    {
        // What is read here may be gone long before the part it belongs to.
        let layer: &Layer<'n> = &self.layer;
        let whole = Place {
            middle: (size.0 / 2.0, size.1 / 2.0),
            size,
            turn: 0.0,
            flip: (false, false),
        };
        let first = data
            .kids
            .iter()
            .find(|k| matches!(&*k.name, "wsp" | "wgp" | "wpc" | "pic"));
        if let Some(shape) = first {
            // The outermost shape says where it stood when it was drawn; here it stands at its place.
            let own = shape
                .kid("spPr")
                .or_else(|| shape.kid("grpSpPr"))
                .and_then(|p| Place::read(p.kid("xfrm")?));
            let from = own.map_or((0.0, 0.0), |o| {
                (o.middle.0 - o.size.0 / 2.0, o.middle.1 - o.size.1 / 2.0)
            });
            let turned = own.is_some_and(|o| o.turn != 0.0);
            let share = |a: f64, b: f64| if b > 0.0 && !turned { a / b } else { 1.0 };
            let scale = own.map_or((1.0, 1.0), |o| {
                (share(size.0, o.size.0), share(size.1, o.size.1))
            });
            // What is turned takes more room than its own size: its middle stays the middle.
            let from = match own {
                Some(o) if turned => (o.middle.0 - size.0 / 2.0, o.middle.1 - size.1 / 2.0),
                _ => from,
            };
            let base = Group {
                own: whole,
                from,
                scale,
            };
            if own.is_none() && &*shape.name == "pic" {
                layer.pictured(shape, whole, &mut self.making);
            } else if &*shape.name == "wpc" {
                layer.shapes(&shape.kids, false, &[], None, &mut self.making);
            } else {
                layer.shapes(
                    std::slice::from_ref(shape),
                    false,
                    &[base],
                    None,
                    &mut self.making,
                );
            }
        } else if whole.sound() {
            layer.data(data, &whole, &[], &mut self.making);
        }
        Shown {
            items: std::mem::take(&mut self.making.items),
            written: std::mem::take(&mut self.making.written),
        }
    }
}
