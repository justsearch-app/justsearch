//! The parts of one Office file: read when they are needed, and kept where many pages share them.
use super::chart;
use super::paint::Theme;
use super::tree::Node;
use super::{LETTERS, STROKES, told};
use crate::metafile::{self, Metafile};
use crate::package::{Package, Rel};
use crate::readers::{Xml, load, walk};
use crate::{Error, Limits};
use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;

/// The parts of one file as they are needed, and the pictures it was asked about.
pub(crate) struct Store {
    pub pkg: Package<Cursor<Vec<u8>>>,
    /// Parts of a file that is no package: the pictures of an older workbook.
    pub given: HashMap<String, Vec<u8>>,
    pub limits: Limits,
    pub parts: HashMap<String, Rc<Part>>,
    themes: HashMap<String, Rc<Theme>>,
    /// The parts that hold a picture, by the number the view asks for them with.
    pub(super) pictures: Vec<Source>,
    /// Drawings kept as orders that many slides show, as the logo of a layout.
    kept: HashMap<String, Rc<Metafile>>,
}
/// A part of the file, and which picture in it where it is a drawing that holds some.
pub(super) type Source = (String, Option<usize>);

pub(crate) struct Part {
    pub tree: Node,
    pub links: Vec<Rel>,
}
impl Part {
    pub fn link(&self, id: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.target.as_str())
    }
    pub fn of_kind(&self, kind: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|r| r.kind.ends_with(kind))
            .map(|r| r.target.as_str())
    }
    pub fn shapes(&self) -> &[Node] {
        self.tree.at(&["cSld", "spTree"]).map_or(&[], |t| &t.kids)
    }
}

impl Store {
    pub fn new(pkg: Package<Cursor<Vec<u8>>>, limits: Limits) -> Self {
        Self {
            pkg,
            given: HashMap::new(),
            limits,
            parts: HashMap::new(),
            themes: HashMap::new(),
            pictures: Vec::new(),
            kept: HashMap::new(),
        }
    }
    pub fn part(&mut self, name: &str) -> Result<Rc<Part>, Error> {
        if let Some(part) = self.parts.get(name) {
            return Ok(part.clone());
        }
        let mut tree = Node::read(&load(&mut self.pkg, name)?, &self.limits)?;
        if &*tree.name == "document-content" {
            tree = chart::open::chart(&tree).unwrap_or_default();
        }
        let links = self.pkg.rels(name).unwrap_or_default();
        Ok(Rc::new(Part { tree, links }))
    }
    /// The paragraphs of a part, without the rest of it.
    pub fn words(&mut self, name: &str) -> Result<Vec<String>, Error> {
        let xml = load(&mut self.pkg, name)?;
        let (mut all, mut line, mut left, mut says) = (Vec::new(), String::new(), LETTERS, false);
        walk(&xml, &self.limits, |e| {
            match e {
                Xml::Start(name, _) => says = name == "t",
                Xml::Text(t) if says => line.push_str(t),
                Xml::End("p") => told(&std::mem::take(&mut line), &mut left, &mut all),
                Xml::End(_) => says = false,
                Xml::Text(_) => {}
            }
            Ok(())
        })?;
        Ok(all)
    }
    /// A part many slides share, kept.
    pub fn shared(&mut self, name: &str) -> Option<Rc<Part>> {
        let part = self.part(name).ok()?;
        self.parts.insert(name.into(), part.clone());
        Some(part)
    }
    pub fn theme(&mut self, of: Option<&Rc<Part>>) -> Rc<Theme> {
        let Some(name) = of.and_then(|p| p.of_kind("/theme")).map(str::to_owned) else {
            return Rc::default();
        };
        if let Some(theme) = self.themes.get(&name) {
            return theme.clone();
        }
        let theme = Rc::new(
            self.part(&name)
                .map(|p| Theme::read(&p.tree))
                .unwrap_or_default(),
        );
        self.themes.insert(name, theme.clone());
        theme
    }

    /// The charts and diagrams a part names, and what stands on them.
    pub fn drawings(&mut self, part: &Part) -> HashMap<String, Rc<Part>> {
        // A chart is a part of its own, and SmartArt keeps a drawing of itself beside its data.
        let drawings = part
            .links
            .iter()
            .filter(|r| {
                ["/diagramDrawing", "/diagramData", "/chart", "/chartEx"]
                    .iter()
                    .any(|k| r.kind.ends_with(k))
            })
            .take(192)
            .map(|r| r.target.clone())
            .collect::<Vec<_>>();
        let mut drawings: HashMap<String, Rc<Part>> = drawings
            .into_iter()
            .filter_map(|n| Some((n.clone(), self.part(&n).ok()?)))
            .collect();
        // What stands on a chart beside its data, and its own colours.
        let beside: Vec<_> = drawings
            .values()
            .flat_map(|d| &d.links)
            .filter(|r| r.kind.ends_with("/chartUserShapes") || r.kind.ends_with("/themeOverride"))
            .take(384)
            .map(|r| r.target.clone())
            .collect();
        for name in beside {
            if let Ok(part) = self.part(&name) {
                drawings.insert(name, part);
            }
        }
        drawings
    }

    pub fn bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        match self.given.get(name) {
            Some(own) => Ok(Some(own.clone())),
            None => self.pkg.part_bytes(name),
        }
    }
    /// The bytes of a picture an earlier answer named by this number.
    pub fn picture(
        &mut self,
        number: usize,
        until: Option<std::time::Instant>,
    ) -> Result<Vec<u8>, Error> {
        self.pkg.again(until);
        let missing = || Error::Xml("missing picture".into());
        let (name, inner) = self
            .pictures
            .get(number)
            .ok_or(Error::TooLarge("picture number"))?
            .clone();
        let bytes = self.bytes(&name)?.ok_or_else(missing)?;
        let Some(inner) = inner else {
            return Ok(bytes);
        };
        let drawing = match self.kept.get(&name) {
            Some(kept) => kept.clone(),
            None => Rc::new(metafile::read(&bytes, until)?.ok_or_else(missing)?),
        };
        drawing.picture(&bytes, inner).ok_or_else(missing)
    }

    /// The drawings a part names that are kept as orders and not as points.
    pub fn metafiles(
        &mut self,
        part: &Part,
        all: &mut HashMap<String, Rc<Metafile>>,
    ) -> Result<(), Error> {
        let old = |name: &str| {
            let end = name.rsplit('.').next().unwrap_or_default();
            end.eq_ignore_ascii_case("emf") || end.eq_ignore_ascii_case("wmf")
        };
        for link in part.links.iter().filter(|r| old(&r.target)).take(64) {
            let name = &link.target;
            if all.contains_key(name) {
                continue;
            }
            if let Some(kept) = self.kept.get(name) {
                all.insert(name.clone(), kept.clone());
                continue;
            }
            let Ok(Some(bytes)) = self.bytes(name) else {
                continue;
            };
            let Some(drawing) = metafile::read(&bytes, self.limits.deadline)? else {
                continue;
            };
            let drawing = Rc::new(drawing);
            let kept: usize = self.kept.values().map(|k| k.weight).sum();
            if kept + drawing.weight <= STROKES {
                self.kept.insert(name.clone(), drawing.clone());
            }
            all.insert(name.clone(), drawing);
        }
        Ok(())
    }
}
