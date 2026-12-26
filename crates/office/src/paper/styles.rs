//! The styles and lists of a Word file, for how its paragraphs, letters and tables look.
use super::look::{Edge, Ink, Para, Run, child, edge, long, on, shade, switch, val, word};
use crate::shapes::paint::Look;
use crate::shapes::tree::Node;
use crate::shapes::{known_signs, sign_font};
use crate::styles::Numbering;
use std::collections::HashMap;
use std::rc::Rc;

/// Styles one behind the other.
const CHAIN: usize = 32;
const STYLES: usize = 20_000;

/// The edges of a table or of one cell: above, right, below, left, between rows, between columns.
pub(super) type Edges = [Option<Edge>; 6];
pub(super) const SIDES: [&[&str]; 6] = [
    &["top"],
    &["right", "end"],
    &["bottom"],
    &["left", "start"],
    &["insideH"],
    &["insideV"],
];
pub(super) fn edges(n: Option<&Node>, look: &Look<'_>) -> Edges {
    SIDES.map(|names| {
        let own = names.iter().find_map(|k| n?.kid(k))?;
        Some(edge(own, look))
    })
}
/// The room inside each side, as far as it is said.
pub(super) fn margins(n: Option<&Node>) -> [Option<f64>; 4] {
    [0, 1, 2, 3].map(|i| {
        let own = SIDES[i].iter().find_map(|k| n?.kid(k))?;
        long(own, "w").map(|v| v.clamp(0.0, 400.0))
    })
}

/// What a table style says of a whole table or of one part of it.
#[derive(Clone, Default)]
pub(super) struct Dress {
    pub run: Run,
    pub para: Para,
    pub edges: Edges,
    pub cell_edges: Edges,
    pub fill: Option<Ink>,
    pub inset: [Option<f64>; 4],
    pub anchor: Option<u8>,
    pub indent: Option<f64>,
    pub align: Option<u8>,
}
impl Dress {
    fn read(n: &Node, look: &Look<'_>) -> Self {
        let table = n.kid("tblPr");
        let cell = n.kid("tcPr");
        Self {
            run: Run::read(n.kid("rPr"), look),
            para: Para::read(n.kid("pPr"), look),
            edges: edges(table.and_then(|t| t.kid("tblBorders")), look),
            cell_edges: edges(cell.and_then(|t| t.kid("tcBorders")), look),
            fill: cell
                .and_then(|t| t.kid("shd"))
                .or_else(|| table.and_then(|t| t.kid("shd")))
                .map(|s| shade(s, look)),
            inset: margins(
                cell.and_then(|t| t.kid("tcMar"))
                    .or_else(|| table.and_then(|t| t.kid("tblCellMar"))),
            ),
            anchor: cell.and_then(anchor),
            indent: table.and_then(|t| long(t.kid("tblInd")?, "w")),
            align: table.and_then(side),
        }
    }
    pub fn over(&self, b: &Self) -> Self {
        let both = |a: Edges, b: Edges| [0, 1, 2, 3, 4, 5].map(|i| a[i].or(b[i]));
        Self {
            run: self.run.over(&b.run),
            para: self.para.over(&b.para),
            edges: both(self.edges, b.edges),
            cell_edges: both(self.cell_edges, b.cell_edges),
            fill: self.fill.or(b.fill),
            inset: [0, 1, 2, 3].map(|i| self.inset[i].or(b.inset[i])),
            anchor: self.anchor.or(b.anchor),
            indent: self.indent.or(b.indent),
            align: self.align.or(b.align),
        }
    }
}
/// Where the words of a cell stand: 0 above, 1 in the middle, 2 below.
pub(super) fn anchor(cell: &Node) -> Option<u8> {
    child(cell, "vAlign").map(|v| match v {
        "center" => 1,
        "bottom" => 2,
        _ => 0,
    })
}
pub(super) fn side(table: &Node) -> Option<u8> {
    child(table, "jc").map(|v| match v {
        "center" => 1,
        "right" | "end" => 2,
        _ => 0,
    })
}

#[derive(Default)]
struct Style {
    based: Option<String>,
    run: Run,
    para: Para,
    dress: Dress,
    parts: HashMap<String, Dress>,
    bands: (Option<u32>, Option<u32>),
}

/// One level of a list.
#[derive(Clone, Default)]
pub(super) struct Level {
    pub para: Para,
    pub run: Run,
    /// The sign before each entry, where it is not counted.
    pub sign: Option<String>,
    /// What stands between the number and the words: 0 a tab, 1 a space, 2 nothing.
    pub then: u8,
    pub align: u8,
    style: Option<String>,
}
type Levels = HashMap<u8, Rc<Level>>;

#[derive(Default)]
pub(super) struct Sheet {
    styles: HashMap<String, Style>,
    defaults: (Run, Para),
    paragraph: Option<String>,
    table: Option<String>,
    abstracts: HashMap<String, Levels>,
    /// Lists by their number: the one they are made after, and levels of their own.
    lists: HashMap<String, (String, Levels)>,
    pub counting: Numbering,
    /// The look of a link, by whatever name the file has for it.
    pub links: Option<String>,
}

impl Sheet {
    pub fn styles(&mut self, tree: &Node, look: &Look<'_>) {
        if let Some(d) = tree.kid("docDefaults") {
            self.defaults = (
                Run::read(d.at(&["rPrDefault", "rPr"]), look),
                Para::read(d.at(&["pPrDefault", "pPr"]), look),
            );
        }
        for s in tree.all("style").take(STYLES) {
            let Some(id) = word(s, "styleId") else {
                continue;
            };
            let kind = word(s, "type").unwrap_or("paragraph");
            if word(s, "default").is_some_and(|v| matches!(v, "1" | "true" | "on")) {
                match kind {
                    "paragraph" => self.paragraph = Some(id.into()),
                    "table" => self.table = Some(id.into()),
                    _ => {}
                }
            }
            let mut style = Style {
                based: child(s, "basedOn").map(str::to_owned),
                run: Run::read(s.kid("rPr"), look),
                para: Para::read(s.kid("pPr"), look),
                ..Style::default()
            };
            if kind == "table" {
                style.dress = Dress::read(s, look);
                let table = s.kid("tblPr");
                let band = |k| child(table?, k)?.trim().parse::<u32>().ok();
                style.bands = (band("tblStyleRowBandSize"), band("tblStyleColBandSize"));
                for part in s.all("tblStylePr") {
                    if let Some(name) = word(part, "type") {
                        style.parts.insert(name.into(), Dress::read(part, look));
                    }
                }
            }
            if child(s, "name").is_some_and(|n| n.eq_ignore_ascii_case("hyperlink")) {
                self.links = Some(id.into());
            }
            self.styles.insert(id.into(), style);
        }
    }

    pub fn lists(&mut self, tree: &Node, look: &Look<'_>) {
        let level = |n: &Node| -> Option<(u8, Rc<Level>)> {
            let at = word(n, "ilvl")?.trim().parse::<u8>().ok()?;
            let run = Run::read(n.kid("rPr"), look);
            let text = child(n, "lvlText").unwrap_or_default();
            let kind = child(n, "numFmt").unwrap_or("decimal");
            let font = run.font.clone().unwrap_or_default();
            let sign = match kind {
                "bullet" if text.trim().is_empty() => Some("•".to_owned()),
                "bullet" => Some(signs(text, &font)),
                "none" if !text.contains('%') => Some(text.to_owned()),
                _ => None,
            };
            Some((
                at,
                Rc::new(Level {
                    para: Para::read(n.kid("pPr"), look),
                    run,
                    sign: sign.map(|s| s.chars().take(40).collect()),
                    then: match child(n, "suff") {
                        Some("space") => 1,
                        Some("nothing") => 2,
                        _ => 0,
                    },
                    align: child(n, "lvlJc").map_or(0, |v| match v {
                        "center" => 1,
                        "right" | "end" => 2,
                        _ => 0,
                    }),
                    style: child(n, "pStyle").map(str::to_owned),
                }),
            ))
        };
        let mut linked = HashMap::new();
        for a in tree.all("abstractNum").take(STYLES) {
            let Some(id) = word(a, "abstractNumId") else {
                continue;
            };
            if let Some(style) = child(a, "numStyleLink") {
                linked.insert(id.to_owned(), style.to_owned());
            }
            self.abstracts
                .insert(id.into(), a.all("lvl").filter_map(level).collect());
        }
        for n in tree.all("num").take(STYLES) {
            let (Some(id), Some(like)) = (word(n, "numId"), child(n, "abstractNumId")) else {
                continue;
            };
            let own = n
                .all("lvlOverride")
                .filter_map(|o| level(o.kid("lvl")?))
                .collect();
            self.lists.insert(id.into(), (like.into(), own));
        }
        // A list that only names a style of lists is the list that style has.
        let through: Vec<_> = self
            .lists
            .iter()
            .filter_map(|(id, (like, _))| {
                let list = self.styles.get(linked.get(like)?)?.para.list.clone()?;
                let target = self.lists.get(&list)?.0.clone();
                Some((id.clone(), target))
            })
            .collect();
        for (id, target) in through {
            if let Some(list) = self.lists.get_mut(&id) {
                list.0 = target;
            }
        }
    }

    pub fn level(&self, list: &str, at: u8) -> Option<Rc<Level>> {
        let (like, own) = self.lists.get(list)?;
        own.get(&at)
            .or_else(|| self.abstracts.get(like)?.get(&at))
            .cloned()
    }

    fn chain<'a>(&'a self, id: Option<&'a str>) -> impl Iterator<Item = (&'a str, &'a Style)> {
        let mut next = id;
        std::iter::from_fn(move || {
            let id = next?;
            let style = self.styles.get(id)?;
            next = style.based.as_deref();
            Some((id, style))
        })
        .take(CHAIN)
    }

    /// What the letters of a paragraph look like before they say anything themselves.
    pub fn run(&self, letters: Option<&str>, paragraph: Option<&str>, table: &Run) -> Run {
        let all = |id| {
            self.chain(id)
                .fold(Run::default(), |near, (_, s)| near.over(&s.run))
        };
        all(letters)
            .crossed(&all(paragraph.or(self.paragraph.as_deref())))
            .crossed(table)
            .over(&self.defaults.0)
    }

    /// The same of a paragraph. Where its style puts it in a list, the list speaks after that
    /// style and before those it is made after.
    pub fn para(&self, own: &Para, style: Option<&str>, table: &Para) -> (Para, Option<Rc<Level>>) {
        let mut all = own.clone();
        let mut found = None;
        let listed = |p: &Para, style: Option<&str>| {
            let list = p.list.as_deref().filter(|l| *l != "0")?;
            let named = || {
                (0..9).find(|i| {
                    self.level(list, *i)
                        .is_some_and(|l| l.style.is_some() && l.style.as_deref() == style)
                })
            };
            let at = own.level.or(p.level).or_else(named).unwrap_or(0);
            self.level(list, at).map(|l| (l, at))
        };
        let mut open = own.list.is_none();
        if let Some((level, at)) = listed(own, None) {
            all = all.over(&level.para);
            all.level = Some(at);
            found = Some(level);
        }
        for (id, s) in self.chain(style.or(self.paragraph.as_deref())) {
            all = all.over(&s.para);
            if open && s.para.list.is_some() {
                open = false;
                if let Some((level, at)) = listed(&s.para, Some(id)) {
                    all = all.over(&level.para);
                    all.level = Some(at);
                    found = Some(level);
                }
            }
        }
        (all.over(table).over(&self.defaults.1), found)
    }

    /// How a table style dresses a whole table, and each part of it by name.
    pub fn dress(&self, style: Option<&str>) -> (Dress, HashMap<String, Dress>, (u32, u32)) {
        let mut whole = Dress::default();
        let mut parts: HashMap<String, Dress> = HashMap::new();
        let mut bands = (None, None);
        for (_, s) in self.chain(style.or(self.table.as_deref())) {
            let mut own = s.dress.clone();
            if let Some(table) = s.parts.get("wholeTable") {
                own = table.over(&own);
            }
            whole = whole.over(&own);
            for (name, part) in &s.parts {
                let known = parts.remove(name).unwrap_or_default();
                parts.insert(name.clone(), known.over(part));
            }
            bands = (bands.0.or(s.bands.0), bands.1.or(s.bands.1));
        }
        let kept = |b: Option<u32>| b.unwrap_or(1).clamp(1, 1000);
        (whole, parts, (kept(bands.0), kept(bands.1)))
    }
}

/// Signs of a sign font as characters every computer has.
pub(super) fn signs(text: &str, font: &str) -> String {
    if sign_font(font) {
        known_signs(text, font)
    } else if text.chars().any(|c| ('\u{f000}'..='\u{f0ff}').contains(&c)) {
        known_signs(text, "Symbol")
    } else {
        text.to_owned()
    }
}

/// What holds for the whole file.
pub(super) struct Settings {
    pub tab: f64,
    pub sides: bool,
    pub mirrored: bool,
    /// The gap below a paragraph and the one above the next are both kept.
    pub both: bool,
    /// The way Word laid pages out in that year.
    pub year: u32,
    pub ground: bool,
    pub map: HashMap<String, String>,
}
impl Settings {
    pub fn read(tree: Option<&Node>) -> Self {
        let compat = tree.and_then(|t| t.kid("compat"));
        let yes = |n: Option<&Node>, k| n.and_then(|n| switch(n, k)).unwrap_or(false);
        let year = compat
            .into_iter()
            .flat_map(|c| c.all("compatSetting"))
            .find(|s| word(s, "name") == Some("compatibilityMode"))
            .and_then(|s| val(s)?.trim().parse().ok());
        let map = tree.and_then(|t| t.kid("clrSchemeMapping"));
        let named = [
            ("bg1", "bg1"),
            ("t1", "tx1"),
            ("bg2", "bg2"),
            ("t2", "tx2"),
            ("accent1", "accent1"),
            ("accent2", "accent2"),
            ("accent3", "accent3"),
            ("accent4", "accent4"),
            ("accent5", "accent5"),
            ("accent6", "accent6"),
            ("hyperlink", "hlink"),
            ("followedHyperlink", "folHlink"),
        ];
        let slot = |v: &str| {
            let to = match v {
                "dark1" => "dk1",
                "dark2" => "dk2",
                "light1" => "lt1",
                "light2" => "lt2",
                "hyperlink" => "hlink",
                "followedHyperlink" => "folHlink",
                v if v.starts_with("accent") && v.len() == 7 => return Some(v.to_owned()),
                _ => return None,
            };
            Some(to.to_owned())
        };
        Self {
            tab: tree
                .and_then(|t| long(t.kid("defaultTabStop")?, "val"))
                .unwrap_or(36.0)
                .clamp(4.0, 720.0),
            sides: yes(tree, "evenAndOddHeaders"),
            mirrored: yes(tree, "mirrorMargins"),
            both: yes(compat, "doNotUseHTMLParagraphAutoSpacing"),
            year: year.unwrap_or(12),
            ground: tree
                .and_then(|t| t.kid("displayBackgroundShape"))
                .is_some_and(on),
            map: map.map_or_else(HashMap::new, |m| {
                let one = |(k, to): (&str, &str)| Some((to.to_owned(), slot(word(m, k)?)?));
                named.into_iter().filter_map(one).collect()
            }),
        }
    }
}
