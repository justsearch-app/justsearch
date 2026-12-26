//! What the styles of an open spreadsheet say of its cells.
use super::STYLES;
use crate::readers::{Xml, walk};
use crate::sheet::formula::Sign;
use crate::sheet::look::{Across, Color, Down, Edge, Font, Look, Looks};
use crate::sheet::odg::Dress;
use crate::sheet::rules::{AREAS, Area, Change, Part, When};
use crate::sheet::xlsx::area;
use crate::sheet::{MAX_SIZE, PIXEL, number};
use crate::units::{self, hash};
use crate::xml::attr;
use crate::{Error, Limits};
use quick_xml::events::BytesStart;
use std::collections::HashMap;

/// Styles that build on each other.
pub const CHAIN: usize = 20;
pub fn length(text: &str) -> Option<f64> {
    units::length(text, None).map(|p| p * PIXEL)
}

pub fn pixels(text: &str) -> Option<u32> {
    length(text).map(|p| p.round().clamp(0.0, f64::from(MAX_SIZE)) as u32)
}

pub fn edge(text: &str) -> (Edge, Color) {
    let (mut thick, mut style, mut own) = (0.0, "", 0);
    for part in text.split_whitespace() {
        if let Some(c) = hash(part) {
            own = c;
        } else if let Some(pixels) = length(part) {
            thick = pixels;
        } else {
            style = part;
        }
    }
    let wide = thick > 1.7;
    let edge = match style {
        "" | "none" | "hidden" => Edge::None,
        style if style.starts_with("double") => Edge::Double,
        "dotted" => Edge::Dotted,
        "dashed" | "fine-dashed" | "dash-dot" | "dash-dot-dot" if wide => Edge::MediumDashed,
        "dashed" | "fine-dashed" | "dash-dot" | "dash-dot-dot" => Edge::Dashed,
        _ if thick > 3.0 => Edge::Thick,
        _ if wide => Edge::Medium,
        _ => Edge::Thin,
    };
    (edge, own)
}

/// What one style says itself; the rest comes from its parent.
#[derive(Default)]
pub struct Style {
    parent: Option<String>,
    said: Vec<Said>,
    /// Of a column its width, of a row its height.
    pub size: Option<u32>,
    pub hidden: bool,
    pub tab: Option<Color>,
    pub right: bool,
    /// Of what lies on the cells.
    dress: Option<Box<Dress>>,
    /// Conditions under which another style is laid over it: what it says, which style, and the
    /// cell it was written for.
    pub maps: Vec<(String, String, String)>,
}

#[derive(Clone)]
pub enum Said {
    Name(String),
    Size(u16),
    Bold(bool),
    Italic(bool),
    Under(u8),
    Struck(bool),
    Raised(u8),
    Color(Option<Color>),
    Fill(Option<Color>),
    Edge(usize, (Edge, Color)),
    Across(Across),
    /// Whether the side is that of the style, or the usual one of the value.
    Fixed(bool),
    Down(Down),
    Wrap(bool),
    Indent(u8),
    Turn(i16),
    Stacked,
    Shrink(bool),
}

#[derive(Default)]
pub struct Styles {
    pub all: HashMap<(char, String), Style>,
    /// Styles of cells by the name a person reads: conditions beside a table use that one.
    shown: HashMap<String, String>,
    /// The names fonts have in this file, and what they are.
    faces: HashMap<String, String>,
    known: HashMap<String, usize>,
    /// The colour a number format gives, and where another format is taken instead.
    numbers: HashMap<String, Shade>,
    formats: HashMap<String, String>,
}

#[derive(Default)]
pub struct Shade {
    color: Option<Color>,
    other: Vec<(String, f64, String)>,
}

/// The families of styles that matter here, each with a letter.
pub fn family(e: &BytesStart<'_>) -> Option<char> {
    match attr(e, "family")?.as_str() {
        "table-cell" => Some('c'),
        "table-column" => Some('w'),
        "table-row" => Some('h'),
        "table" => Some('t'),
        "text" => Some('s'),
        "graphic" => Some('g'),
        "paragraph" => Some('p'),
        _ => None,
    }
}

impl Styles {
    pub fn read(&mut self, xml: &str, l: &Limits) -> Result<(), Error> {
        let mut open: Option<((char, String), Style)> = None;
        let mut format: Option<(String, Shade)> = None;
        let mut body = false;
        walk(xml, l, |e| {
            match e {
                Xml::Start("body", _) => body = true,
                _ if body => {}
                Xml::Start("font-face", e) => {
                    if let (Some(name), Some(font)) = (attr(e, "name"), attr(e, "font-family")) {
                        self.faces.insert(name, bare(&font));
                    }
                }
                Xml::Start(name @ ("style" | "default-style"), e) => {
                    open = family(e).map(|family| {
                        // What every cell begins with has a name no style can have.
                        let own = attr(e, "name").filter(|_| name == "style");
                        let key = (family, own.unwrap_or_default());
                        if let Some(format) = attr(e, "data-style-name") {
                            self.formats.insert(key.1.clone(), format);
                        }
                        if family == 'c'
                            && let Some(shown) = attr(e, "display-name")
                            && self.shown.len() < STYLES
                        {
                            self.shown.insert(shown, key.1.clone());
                        }
                        let parent = attr(e, "parent-style-name");
                        let style = Style {
                            parent,
                            ..Style::default()
                        };
                        (key, style)
                    });
                }
                Xml::End("style" | "default-style") => {
                    if let Some((key, style)) = open.take()
                        && self.all.len() < STYLES
                    {
                        self.all.insert(key, style);
                    }
                }
                Xml::Start(kind, e) if kind.ends_with("-style") => {
                    format = attr(e, "name").map(|name| (name, Shade::default()));
                }
                Xml::End(kind) if kind.ends_with("-style") => {
                    if let Some((name, shade)) = format.take()
                        && self.numbers.len() < STYLES
                        && (shade.color.is_some() || !shade.other.is_empty())
                    {
                        self.numbers.insert(name, shade);
                    }
                }
                Xml::Start("map", e) if open.is_some() => {
                    let get = |key| attr(e, key).unwrap_or_default();
                    if let Some((_, style)) = &mut open
                        && style.maps.len() < 100
                    {
                        let one = (
                            get("condition"),
                            get("apply-style-name"),
                            get("base-cell-address"),
                        );
                        style.maps.push(one);
                    }
                }
                Xml::Start("map", e) => {
                    if let Some((_, shade)) = &mut format
                        && let Some((sign, than)) = attr(e, "condition").as_deref().and_then(than)
                        && shade.other.len() < 10
                    {
                        let name = attr(e, "apply-style-name").unwrap_or_default();
                        shade.other.push((sign, than, name));
                    }
                }
                Xml::Start("text-properties", e) if format.is_some() => {
                    if let Some((_, shade)) = &mut format {
                        shade.color = attr(e, "color").as_deref().and_then(hash);
                    }
                }
                Xml::Start(kind, e) if kind.ends_with("-properties") => {
                    if let Some((_, style)) = &mut open {
                        style.properties(kind, e);
                    }
                }
                _ => {}
            }
            Ok(())
        })
    }

    /// The parts of a style, those of its parents first.
    pub fn chain(&self, family: char, name: &str) -> Vec<&Said> {
        self.line(family, name)
            .iter()
            .rev()
            .flat_map(|s| &s.said)
            .collect()
    }
    /// A style, the one it builds on and so forth.
    fn line(&self, family: char, name: &str) -> Vec<&Style> {
        let mut chain = Vec::new();
        let mut name = Some(name);
        while let Some(own) = name.filter(|n| !n.is_empty() && chain.len() < CHAIN) {
            let Some(style) = self.all.get(&(family, own.to_owned())) else {
                break;
            };
            chain.push(style);
            name = style.parent.as_deref();
        }
        if matches!(family, 'c' | 'g') {
            chain.extend(self.all.get(&(family, String::new())));
        }
        chain
    }

    /// How a shape looks and what its words begin with.
    pub fn dress(&self, name: &str) -> (Dress, Font, Option<Across>) {
        let mut dress = Dress::default();
        for style in self.line('g', name) {
            if let Some(own) = &style.dress {
                dress = dress.over(own);
            }
        }
        let mut font = Font {
            size: 100,
            ..Font::default()
        };
        let across = self.written('g', name, &mut font);
        (dress, font, across)
    }
    /// The side a paragraph stands at, if its style says so, and its letters.
    pub fn paragraph(&self, name: &str, font: &mut Font) -> Option<Across> {
        self.written('p', name, font)
    }
    fn written(&self, family: char, name: &str, font: &mut Font) -> Option<Across> {
        let mut own = None;
        for said in self.chain(family, name) {
            match said {
                Said::Across(across) => own = Some(*across),
                said => self.font(font, said),
            }
        }
        own
    }

    pub fn cell(&self, name: &str) -> Look {
        let mut look = Look::default();
        look.font.size = 100;
        let mut fixed = true;
        for said in self.chain('c', name) {
            match said {
                Said::Fill(c) => look.fill = *c,
                Said::Edge(side, edge) => look.edges[*side] = *edge,
                Said::Across(across) => look.across = *across,
                Said::Fixed(own) => fixed = *own,
                Said::Down(down) => look.down = *down,
                Said::Wrap(wrap) => look.wrap = *wrap,
                Said::Indent(n) => look.indent = *n,
                Said::Turn(turn) => look.turn = *turn,
                Said::Stacked => look.turn = 255,
                Said::Shrink(shrink) => look.shrink = *shrink,
                said => self.font(&mut look.font, said),
            }
        }
        if !fixed {
            (look.across, look.indent) = (Across::Usual, 0);
        }
        look.wrap |= look.across == Across::Justify;
        look
    }

    pub fn font(&self, font: &mut Font, said: &Said) {
        match said {
            Said::Name(name) => font.name = self.faces.get(name).unwrap_or(name).clone(),
            Said::Size(size) => font.size = *size,
            Said::Bold(on) => font.bold = *on,
            Said::Italic(on) => font.italic = *on,
            Said::Under(n) => font.under = *n,
            Said::Struck(on) => font.struck = *on,
            Said::Raised(n) => font.raised = *n,
            Said::Color(c) => font.color = *c,
            _ => {}
        }
    }

    /// What a style laid over a cell changes: only what is said by itself and by its parents up to
    /// the one every cell has.
    pub fn change(&self, name: &str) -> Change {
        let mut change = Change::default();
        let known = self.all.contains_key(&('c', name.to_owned()));
        let known = known || crate::hidden::plant("sheet-condition-style-unknown");
        let shown = self.shown.get(name).filter(|_| !known);
        let mut name = Some(shown.map_or(name, String::as_str));
        for _ in 0..CHAIN {
            let Some(own) = name.filter(|n| !n.is_empty() && *n != "Default") else {
                break;
            };
            let Some(style) = self.all.get(&('c', own.to_owned())) else {
                break;
            };
            let mut one = Change::default();
            for said in &style.said {
                match said {
                    Said::Bold(on) => one.bold = Some(*on),
                    Said::Italic(on) => one.italic = Some(*on),
                    Said::Struck(on) => one.struck = Some(*on),
                    Said::Under(n) => one.under = Some(*n),
                    Said::Color(c) => one.color = Some(c.unwrap_or(0)),
                    Said::Fill(c) => one.fill = Some(*c),
                    Said::Edge(side, edge) => one.edges[*side] = Some(*edge),
                    _ => {}
                }
            }
            change.under(&one);
            name = style.parent.as_deref();
        }
        change
    }
    /// The conditions a cell of this style is under.
    pub fn maps(&self, name: &str) -> Option<&Style> {
        let mut name = Some(name.to_owned());
        for _ in 0..CHAIN {
            let style = self.all.get(&('c', name?))?;
            if !style.maps.is_empty() {
                return Some(style);
            }
            name = style.parent.clone();
        }
        None
    }

    pub fn look(&mut self, name: &str, looks: &mut Looks) -> usize {
        if let Some(n) = self.known.get(name) {
            return *n;
        }
        let n = looks.number(self.cell(name));
        self.known.insert(name.to_owned(), n);
        n
    }

    /// The colour the number format of a cell gives this value.
    pub fn shade(&self, style: &str, value: f64) -> Option<Color> {
        let mut style = Some(style);
        let mut format = None;
        for _ in 0..CHAIN {
            let own = style?;
            format = self.formats.get(own);
            if format.is_some() {
                break;
            }
            let key = ('c', own.to_owned());
            style = self.all.get(&key).and_then(|s| s.parent.as_deref());
        }
        let shade = self.numbers.get(format?)?;
        let holds = |(sign, than, _): &&(String, f64, String)| match sign.as_str() {
            "<" => value < *than,
            "<=" => value <= *than,
            ">" => value > *than,
            ">=" => value >= *than,
            "=" => value == *than,
            "!=" => value != *than,
            _ => false,
        };
        match shade.other.iter().find(holds) {
            Some((_, _, name)) => self.numbers.get(name)?.color,
            None => shade.color,
        }
    }
}

/// `value()>=0` as its sign and number.
pub fn than(condition: &str) -> Option<(String, f64)> {
    let rest = condition.trim().strip_prefix("value()")?;
    let end = rest.find(|c: char| !matches!(c, '<' | '>' | '=' | '!'))?;
    Some((rest[..end].to_owned(), rest[end..].trim().parse().ok()?))
}

/// Cuts at a sign that stands in no quotes and no brackets.
pub fn cut(text: &str, at: impl Fn(char) -> bool) -> Vec<&str> {
    let (mut quote, mut deep, mut from, mut all) = (None, 0i32, 0, Vec::new());
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(own), c) if c == own => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => deep += 1,
            (None, ')' | ']') => deep -= 1,
            (None, c) if deep == 0 && at(c) => {
                all.push(&text[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    all.push(&text[from..]);
    all
}

/// `2012-04-01T12:00:00` as days, as other cells count them.
pub fn days(date: &str) -> Option<f64> {
    let (day, time) = date.split_once('T').unwrap_or((date, ""));
    let mut parts = day.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=9_999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut seconds = 0.0;
    for part in time.split(':').take(3) {
        seconds = seconds * 60.0 + part.parse::<f64>().unwrap_or(0.0);
    }
    Some((crate::format::days(y, m, d) + 25_569) as f64 + seconds / 86_400.0)
        .filter(|x| x.is_finite())
}

/// `'April 2012'.B4:'April 2012'.B9` and further ones after a space, without the sheet.
pub fn areas(text: &str) -> Vec<Area> {
    let place = |text: &str| cut(text, |c| c == '.').last().map(|s| (*s).to_owned());
    let one = |text: &str| {
        let ends = cut(text, |c| c == ':').into_iter().map(place);
        area(&ends.collect::<Option<Vec<_>>>()?.join(":"))
    };
    let all = cut(text, char::is_whitespace).into_iter().take(AREAS);
    all.filter_map(one).collect()
}

/// A condition in either of the two forms the files have.
pub fn when(text: &str) -> Option<When> {
    let text = text.trim().trim_start_matches("of:").trim();
    let text = text.strip_prefix("cell-content()").unwrap_or(text).trim();
    if let Some((sign, rest)) = Sign::before(text, "!=") {
        return Some(When::Is(sign, rest.into()));
    }
    let (name, inner) = match text.split_once('(') {
        Some((name, rest)) => (name, rest.trim_end().strip_suffix(')')?),
        None => (text, ""),
    };
    let between = |within| match &cut(inner, |c| c == ',')[..] {
        [a, b] => Some(When::Between(within, (*a).into(), (*b).into())),
        _ => None,
    };
    let says = |part, on| {
        let words = inner.trim().strip_prefix('"')?.strip_suffix('"')?;
        (!words.is_empty()).then(|| When::Says(part, on, words.replace("\"\"", "\"")))
    };
    let top = |percent, lowest| {
        let count = inner.trim().parse().ok()?;
        Some(When::Top {
            count,
            percent,
            lowest,
        })
    };
    let mean = |above, equal| Some(When::Mean { above, equal });
    match name.trim() {
        "formula-is" | "is-true-formula" => Some(When::True(inner.into())),
        "between" | "cell-content-is-between" => between(true),
        "not-between" | "cell-content-is-not-between" => between(false),
        "contains-text" => says(Part::Within, true),
        "not-contains-text" => says(Part::Within, false),
        "begins-with" => says(Part::Start, true),
        "ends-with" => says(Part::End, true),
        "duplicate" => Some(When::Twice(true)),
        "unique" => Some(When::Twice(false)),
        "is-error" => Some(When::Fault(true)),
        "is-no-error" => Some(When::Fault(false)),
        "top-elements" => top(false, false),
        "bottom-elements" => top(false, true),
        "top-percent" => top(true, false),
        "bottom-percent" => top(true, true),
        "above-average" => mean(true, false),
        "below-average" => mean(false, false),
        "above-equal-average" => mean(true, true),
        "below-equal-average" => mean(false, true),
        _ => None,
    }
}

pub fn bare(font: &str) -> String {
    let first = font.split(',').next().unwrap_or_default();
    first.trim().trim_matches(['\'', '"']).to_owned()
}

impl Style {
    fn properties(&mut self, kind: &str, e: &BytesStart<'_>) {
        let get = |key: &str| attr(e, key);
        let is = |key: &str, value: &str| get(key).map(|v| v == value);
        match kind {
            "table-column-properties" => {
                self.size = get("column-width").as_deref().and_then(pixels);
            }
            "table-row-properties" => {
                self.size = get("row-height").as_deref().and_then(pixels);
            }
            "table-properties" => {
                self.hidden = is("display", "false").unwrap_or(false);
                self.tab = get("tab-color").as_deref().and_then(hash);
                self.right = get("writing-mode").is_some_and(|m| m.starts_with("rl"));
            }
            "graphic-properties" => self.dress = Some(Box::new(Dress::read(e))),
            "text-properties" => self.letters(e),
            "paragraph-properties" => {
                if let Some(side) = get("text-align") {
                    self.said.push(Said::Across(match side.as_str() {
                        "center" => Across::Middle,
                        "end" | "right" => Across::Right,
                        "justify" => Across::Justify,
                        _ => Across::Left,
                    }));
                }
                if let Some(left) = get("margin-left").as_deref().and_then(length) {
                    self.said
                        .push(Said::Indent((left / 9.0).round().clamp(0.0, 250.0) as u8));
                }
            }
            "table-cell-properties" => {
                if let Some(fill) = get("background-color") {
                    self.said.push(Said::Fill(hash(&fill)));
                }
                if let Some(all) = get("border") {
                    let edge = edge(&all);
                    self.said.extend((0..4).map(|side| Said::Edge(side, edge)));
                }
                let sides = ["border-left", "border-right", "border-top", "border-bottom"];
                for (side, key) in sides.into_iter().enumerate() {
                    if let Some(one) = get(key) {
                        self.said.push(Said::Edge(side, edge(&one)));
                    }
                }
                if let Some(down) = get("vertical-align") {
                    self.said.push(Said::Down(match down.as_str() {
                        "top" => Down::Top,
                        "middle" => Down::Middle,
                        _ => Down::Bottom,
                    }));
                }
                self.said.extend(is("wrap-option", "wrap").map(Said::Wrap));
                self.said
                    .extend(is("text-align-source", "fix").map(Said::Fixed));
                self.said
                    .extend(is("shrink-to-fit", "true").map(Said::Shrink));
                if is("direction", "ttb") == Some(true) {
                    self.said.push(Said::Stacked);
                }
                if let Some(turn) = number::<f64>(e, "rotation-angle").filter(|t| t.is_finite()) {
                    let turn = turn.rem_euclid(360.0) as i16;
                    self.said.push(Said::Turn(match turn {
                        0..=90 => turn,
                        270..360 => turn - 360,
                        _ => 0,
                    }));
                }
            }
            _ => {}
        }
    }

    fn letters(&mut self, e: &BytesStart<'_>) {
        let get = |key: &str| attr(e, key);
        if let Some(name) = get("font-name").or_else(|| get("font-family").map(|f| bare(&f))) {
            self.said.push(Said::Name(name));
        }
        if let Some(size) = get("font-size").as_deref().and_then(length) {
            let size = (size * 7.5).round().clamp(10.0, 4_090.0) as u16;
            self.said.push(Said::Size(size));
        }
        if let Some(weight) = get("font-weight") {
            let bold = weight == "bold" || weight.parse::<u32>().is_ok_and(|w| w >= 600);
            self.said.push(Said::Bold(bold));
        }
        if let Some(style) = get("font-style") {
            self.said.push(Said::Italic(style != "normal"));
        }
        if let Some(style) = get("text-underline-style") {
            let twice = get("text-underline-type").is_some_and(|t| t == "double");
            self.said
                .push(Said::Under(u8::from(style != "none") << u8::from(twice)));
        }
        if let Some(style) = get("text-line-through-style") {
            self.said.push(Said::Struck(style != "none"));
        }
        if let Some(place) = get("text-position") {
            let place = place.split_whitespace().next().unwrap_or_default();
            self.said.push(Said::Raised(match place {
                "super" => 1,
                "sub" => 2,
                place => match place.trim_end_matches('%').parse::<f64>() {
                    Ok(up) if up > 0.0 => 1,
                    Ok(down) if down < 0.0 => 2,
                    _ => 0,
                },
            }));
        }
        if get("use-window-font-color").is_some_and(|v| v == "true") {
            self.said.push(Said::Color(None));
        } else if let Some(c) = get("color") {
            self.said.push(Said::Color(hash(&c)));
        }
    }
}
