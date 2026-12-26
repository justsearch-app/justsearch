//! Paragraph styles (headings, style-level numbering) and list numbering (ECMA-376 Part 1, 17.7, 17.9).

use crate::xml::{Clock, Ns, attr, ns_of, xml_err};
use crate::{Error, Limits};
use quick_xml::NsReader;
use quick_xml::events::Event;
use std::collections::{HashMap, HashSet};

/// What a paragraph style contributes: a heading level and numbering, inherited through `basedOn`;
/// and what paragraph and character styles and the document defaults say of how runs are drawn
/// (evidence: which text the file hides).
#[derive(Default)]
pub struct Styles {
    pub heading: HashMap<String, u8>,
    pub numbering: HashMap<String, (String, u8)>,
    /// Run properties of paragraph and character styles, by id, with their `basedOn`.
    pub runs: HashMap<String, StyleRun>,
    /// `w:docDefaults/w:rPrDefault/w:rPr`.
    pub defaults: RunProps,
    /// The paragraph style a paragraph without `w:pStyle` takes (`w:default="1"`).
    pub default_paragraph: Option<String>,
}

/// A style's own run properties, its `basedOn`, and whether its paragraph properties shade.
#[derive(Clone, Default)]
pub struct StyleRun {
    pub based: Option<String>,
    pub props: RunProps,
    pub shaded: bool,
}

/// A text colour as far as hiding is concerned: only an explicit white is ever told apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    White,
    Other,
}

/// The run properties that decide whether text is drawn so that a reader cannot see it
/// (ECMA-376 Part 1, 17.3.2). `None`: not set at this level.
#[derive(Clone, Default, Debug)]
pub struct RunProps {
    pub vanish: Option<bool>,
    /// Font sizes in half-points (`w:sz`, `w:szCs`).
    pub sz: Option<u32>,
    pub sz_cs: Option<u32>,
    pub color: Option<Colour>,
    /// Shading or highlight set at this level.
    pub shaded: bool,
    /// Outline, shadow, emboss, imprint or a later Office text effect: white text may show.
    pub effects: bool,
    /// The run uses its complex-script properties (`w:cs`, `w:rtl`).
    pub cs: bool,
    /// `w:rStyle` (direct properties only).
    pub style: Option<String>,
    /// How it looks to a reader; it decides nothing of what is hidden.
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub struck: Option<bool>,
}
fn on(e: &quick_xml::events::BytesStart<'_>) -> bool {
    !matches!(attr(e, "val").as_deref(), Some("0" | "false" | "off"))
}
impl RunProps {
    /// Take one child of a `w:rPr`.
    pub(crate) fn set(&mut self, ns: Ns, local: &str, e: &quick_xml::events::BytesStart<'_>) {
        if ns != Ns::W {
            // A later Office text effect (w14 outline, shadow, glow and the like).
            self.effects = true;
            return;
        }
        let size = || attr(e, "val").map(|v| v.parse::<u32>().unwrap_or(u32::MAX));
        match local {
            "vanish" => self.vanish = Some(on(e)),
            "b" => self.bold = Some(on(e)),
            "i" => self.italic = Some(on(e)),
            "strike" | "dstrike" => self.struck = Some(on(e)),
            "sz" => self.sz = size(),
            "szCs" => self.sz_cs = size(),
            "color" => {
                let white = attr(e, "val").is_some_and(|v| v.eq_ignore_ascii_case("FFFFFF"))
                    && attr(e, "themeColor").is_none();
                self.color = Some(if white { Colour::White } else { Colour::Other });
            }
            "shd" => self.shaded = true,
            "highlight" => self.shaded |= attr(e, "val").is_none_or(|v| v != "none"),
            "outline" | "shadow" | "emboss" | "imprint" => self.effects |= on(e),
            "cs" | "rtl" => self.cs |= on(e),
            "rStyle" => self.style = attr(e, "val"),
            _ => {}
        }
    }
    /// These properties with `upper`'s set over them.
    pub fn under(&self, upper: &RunProps) -> RunProps {
        RunProps {
            vanish: upper.vanish.or(self.vanish),
            sz: upper.sz.or(self.sz),
            sz_cs: upper.sz_cs.or(self.sz_cs),
            color: upper.color.or(self.color),
            shaded: self.shaded || upper.shaded,
            effects: self.effects || upper.effects,
            cs: self.cs || upper.cs,
            style: upper.style.clone().or_else(|| self.style.clone()),
            bold: upper.bold.or(self.bold),
            italic: upper.italic.or(self.italic),
            struck: upper.struck.or(self.struck),
        }
    }
}
impl Styles {
    /// A style's run properties through its `basedOn` chain (bounded: chains can loop in
    /// damaged files), and whether a paragraph style of the chain shades its paragraphs.
    pub fn chain(&self, id: Option<&str>) -> (RunProps, bool) {
        let mut ids = Vec::new();
        let mut cur = id;
        while let Some(id) = cur {
            if ids.len() == 32 || ids.contains(&id) {
                break;
            }
            let Some(s) = self.runs.get(id) else { break };
            ids.push(id);
            cur = s.based.as_deref();
        }
        let mut props = RunProps::default();
        let mut shaded = false;
        for id in ids.iter().rev() {
            let s = &self.runs[*id];
            props = props.under(&s.props);
            shaded |= s.shaded;
        }
        (props, shaded)
    }
}

fn depth_guard(depth: &mut usize, limits: &Limits) -> Result<(), Error> {
    *depth += 1;
    if *depth > limits.max_depth {
        return Err(Error::TooLarge("xml depth"));
    }
    Ok(())
}

/// A style is a heading if it is named "heading N" or "Title", or has an outline level (17.3.1.20).
pub fn parse_styles(xml: &str, limits: &Limits) -> Result<Styles, Error> {
    #[derive(Default)]
    struct S {
        name: Option<String>,
        outline: Option<u8>,
        based: Option<String>,
        num_id: Option<String>,
        ilvl: Option<u8>,
    }
    let mut styles: HashMap<String, S> = HashMap::new();
    let mut out = Styles::default();
    let mut reader = NsReader::from_str(xml);
    let mut current: Option<String> = None;
    // Run properties: the paragraph or character style being read, and the open elements.
    let mut run_style: Option<String> = None;
    let mut path: Vec<(Ns, String)> = Vec::new();
    let mut depth = 0usize;
    let mut in_change = 0usize; // inside w:pPrChange (earlier, tracked properties)
    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        let (ns, ev) = reader.read_resolved_event().map_err(xml_err)?;
        let ns = ns_of(&ns);
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let start = matches!(ev, Event::Start(_));
                if start {
                    depth_guard(&mut depth, limits)?;
                }
                let name = e.local_name();
                let name: &str = name.as_ref();
                // A run property of a style (`w:style/w:rPr/*`) or of the document defaults
                // (`w:docDefaults/w:rPrDefault/w:rPr/*`); a shading of a paragraph style.
                if in_change == 0 {
                    let parent = |i: usize| path.iter().rev().nth(i).map(|(n, l)| (*n, l.as_str()));
                    if parent(0) == Some((Ns::W, "rPr")) {
                        match parent(1) {
                            Some((Ns::W, "style")) => {
                                if let Some(s) =
                                    run_style.as_ref().and_then(|id| out.runs.get_mut(id))
                                {
                                    s.props.set(ns, name, e);
                                }
                            }
                            Some((Ns::W, "rPrDefault")) => out.defaults.set(ns, name, e),
                            _ => {}
                        }
                    } else if ns == Ns::W
                        && name == "shd"
                        && parent(0) == Some((Ns::W, "pPr"))
                        && parent(1) == Some((Ns::W, "style"))
                        && let Some(s) = run_style.as_ref().and_then(|id| out.runs.get_mut(id))
                    {
                        s.shaded = true;
                    }
                }
                if start {
                    path.push((ns, name.to_owned()));
                }
                if ns != Ns::W {
                    continue;
                }
                let local = name;
                if local == "pPrChange" || local == "rPrChange" {
                    if start {
                        in_change += 1;
                    }
                    continue;
                }
                if in_change > 0 {
                    continue;
                }
                if local == "style" {
                    let id = attr(e, "styleId").unwrap_or_default();
                    let kind = attr(e, "type");
                    let kind = kind.as_deref().unwrap_or("paragraph");
                    run_style = None;
                    if matches!(kind, "paragraph" | "character") {
                        out.runs.insert(id.clone(), StyleRun::default());
                        run_style = Some(id.clone());
                        if kind == "paragraph"
                            && attr(e, "default").is_some_and(|v| v == "1" || v == "true")
                        {
                            out.default_paragraph = Some(id.clone());
                        }
                    }
                    if kind == "paragraph" {
                        styles.insert(id.clone(), S::default());
                        current = Some(id);
                    } else {
                        current = None;
                    }
                    continue;
                }
                if local == "basedOn"
                    && let Some(s) = run_style.as_ref().and_then(|id| out.runs.get_mut(id))
                {
                    s.based = attr(e, "val");
                }
                let Some(s) = current.as_ref().and_then(|id| styles.get_mut(id)) else {
                    continue;
                };
                let v = attr(e, "val");
                match local {
                    "name" => s.name = v,
                    "outlineLvl" => s.outline = v.and_then(|v| v.parse().ok()),
                    "basedOn" => s.based = v,
                    "numId" => s.num_id = v,
                    "ilvl" => s.ilvl = v.and_then(|v| v.parse().ok()),
                    _ => {}
                }
            }
            Event::End(ref e) => {
                depth = depth.saturating_sub(1);
                path.pop();
                if ns == Ns::W {
                    match e.local_name().as_ref() {
                        "style" => {
                            current = None;
                            run_style = None;
                        }
                        "pPrChange" | "rPrChange" => in_change = in_change.saturating_sub(1),
                        _ => {}
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    let heading_of = |s: &S| -> Option<u8> {
        if let Some(n) = &s.name {
            let n = n.to_ascii_lowercase();
            if n == "title" {
                return Some(1);
            }
            if let Some(l) = n
                .strip_prefix("heading ")
                .and_then(|r| r.trim().parse::<u8>().ok())
                && (1..=9).contains(&l)
            {
                return Some(l);
            }
        }
        s.outline.filter(|&l| l < 9).map(|l| l + 1)
    };
    for id in styles.keys() {
        // Walk the basedOn chain (bounded: chains can loop in damaged files).
        let (mut heading, mut num, mut ilvl) = (None, None, None);
        let mut cur = id;
        for _ in 0..32 {
            let Some(s) = styles.get(cur) else { break };
            heading = heading.or_else(|| heading_of(s));
            num = num.or_else(|| s.num_id.clone());
            ilvl = ilvl.or(s.ilvl);
            match s.based.as_ref().filter(|b| styles.contains_key(*b)) {
                Some(b) => cur = b,
                None => break,
            }
        }
        if let Some(l) = heading {
            out.heading.insert(id.clone(), l.min(6));
        }
        if let Some(n) = num {
            out.numbering.insert(id.clone(), (n, ilvl.unwrap_or(0)));
        }
    }
    Ok(out)
}

#[derive(Clone)]
struct Level {
    fmt: String,
    text: String,
    start: u32,
    /// `w:lvlRestart` (17.9.10): restart after a use of this level number (1-based); 0 = never.
    restart: Option<u32>,
    /// `w:isLgl` (17.9.4): show every level's number in decimal.
    legal: bool,
}

/// List definitions and the running counters (17.9): a paragraph's numId points at a `w:num`,
/// which points at an abstract definition with up to nine levels. Paragraphs of different `w:num`
/// instances of one abstract definition continue one sequence, unless the instance overrides the
/// start value, which restarts it the first time that instance is used.
#[derive(Default)]
pub struct Numbering {
    abstracts: HashMap<String, HashMap<u8, Level>>,
    nums: HashMap<String, (String, HashMap<u8, u32>)>,
    counters: HashMap<String, [Option<i64>; 9]>,
    started: HashSet<String>,
    /// Level definitions a `w:num` replaces through `w:lvlOverride/w:lvl` (17.9.8).
    num_levels: HashMap<String, HashMap<u8, Level>>,
}

pub fn parse_numbering(xml: &str, limits: &Limits) -> Result<Numbering, Error> {
    let mut n = Numbering::default();
    let mut reader = NsReader::from_str(xml);
    let mut depth = 0usize;
    let (mut abs, mut lvl, mut num, mut over): (
        Option<String>,
        Option<u8>,
        Option<String>,
        Option<u8>,
    ) = (None, None, None, None);
    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        let (ns, ev) = reader.read_resolved_event().map_err(xml_err)?;
        let ns = ns_of(&ns);
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if matches!(ev, Event::Start(_)) {
                    depth_guard(&mut depth, limits)?;
                }
                if ns != Ns::W {
                    continue;
                }
                let v = || attr(e, "val");
                match e.local_name().as_ref() {
                    "abstractNum" => {
                        abs = attr(e, "abstractNumId");
                        if let Some(a) = &abs {
                            n.abstracts.entry(a.clone()).or_default();
                        }
                    }
                    "num" => {
                        num = attr(e, "numId");
                        if let Some(id) = &num {
                            n.nums
                                .entry(id.clone())
                                .or_insert_with(|| (String::new(), HashMap::new()));
                        }
                    }
                    "abstractNumId" => {
                        if let (Some(entry), Some(a)) =
                            (num.as_ref().and_then(|id| n.nums.get_mut(id)), v())
                        {
                            entry.0 = a;
                        }
                    }
                    "lvlOverride" => over = attr(e, "ilvl").and_then(|v| v.parse().ok()),
                    "startOverride" => {
                        if let (Some(entry), Some(l), Some(s)) = (
                            num.as_ref().and_then(|id| n.nums.get_mut(id)),
                            over,
                            v().and_then(|v| v.parse().ok()),
                        ) {
                            entry.1.insert(l, s);
                        }
                    }
                    "lvl" => {
                        lvl = attr(e, "ilvl")
                            .and_then(|v| v.parse().ok())
                            .filter(|&l: &u8| l < 9);
                        let fresh = Level {
                            fmt: "decimal".into(),
                            text: String::new(),
                            start: 0,
                            restart: None,
                            legal: false,
                        };
                        match (&num, &abs, lvl) {
                            (Some(id), _, Some(l)) => {
                                n.num_levels.entry(id.clone()).or_default().insert(l, fresh);
                            }
                            (None, Some(a), Some(l)) => {
                                n.abstracts.entry(a.clone()).or_default().insert(l, fresh);
                            }
                            _ => {}
                        }
                    }
                    k @ ("start" | "numFmt" | "lvlText" | "lvlRestart" | "isLgl") => {
                        let target = match (&num, &abs, lvl) {
                            (Some(id), _, Some(l)) => {
                                n.num_levels.get_mut(id).and_then(|m| m.get_mut(&l))
                            }
                            (None, Some(a), Some(l)) => {
                                n.abstracts.get_mut(a).and_then(|m| m.get_mut(&l))
                            }
                            _ => None,
                        };
                        if let Some(level) = target {
                            let val = v().unwrap_or_default();
                            match k {
                                "start" => level.start = val.parse().unwrap_or(0),
                                "numFmt" => level.fmt = val,
                                "lvlRestart" => level.restart = val.parse().ok(),
                                "isLgl" => {
                                    level.legal = !matches!(val.as_str(), "0" | "false" | "off")
                                }
                                _ => level.text = val,
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => {
                depth = depth.saturating_sub(1);
                if ns == Ns::W {
                    match e.local_name().as_ref() {
                        "abstractNum" => abs = None,
                        "num" => num = None,
                        "lvl" => lvl = None,
                        "lvlOverride" => over = None,
                        _ => {}
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(n)
}

impl Numbering {
    /// Advance the counter for a numbered paragraph and return its label ("1.2.", "a)", "•").
    pub fn label(&mut self, num_id: &str, ilvl: u8) -> Option<String> {
        let ilvl = ilvl.min(8);
        let (abs, overrides) = self.nums.get(num_id)?;
        let base = self.abstracts.get(abs)?;
        let mut levels = base.clone();
        if let Some(over) = self.num_levels.get(num_id) {
            levels.extend(over.iter().map(|(k, v)| (*k, v.clone())));
        }
        let level = levels.get(&ilvl)?.clone();
        let counters = self.counters.entry(abs.clone()).or_insert([None; 9]);
        if !overrides.is_empty() && self.started.insert(num_id.to_string()) {
            for (&l, &s) in overrides {
                if (l as usize) < 9 {
                    counters[l as usize] = Some(s as i64 - 1);
                }
            }
        }
        let i = ilvl as usize;
        counters[i] = Some(match counters[i] {
            Some(c) => c.saturating_add(1),
            None => level.start as i64,
        });
        // Deeper levels restart, unless their lvlRestart names a level above this one or never.
        for (j, c) in counters.iter_mut().enumerate().skip(i + 1) {
            let restart = levels.get(&(j as u8)).and_then(|l| l.restart);
            if restart.is_none_or(|r| r != 0 && (i as u32) < r) {
                *c = None;
            }
        }
        // A level shown before it was ever used counts as used at its start value, so its next
        // paragraph continues from there (Word: "2.a.I" then "2.b").
        for (l, c) in counters.iter_mut().enumerate().take(i) {
            if c.is_none() {
                *c = Some(levels.get(&(l as u8)).map_or(1, |x| x.start) as i64);
            }
        }
        match level.fmt.as_str() {
            "bullet" => return Some("•".into()),
            "none" => return None,
            _ => {}
        }
        // %1..%9 in the level text stand for the counters of levels 1..9 (17.9.11).
        let mut s = String::new();
        let mut chars = level.text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '%'
                && let Some(d) = chars
                    .peek()
                    .and_then(|d| d.to_digit(10))
                    .filter(|d| (1..=9).contains(d))
            {
                chars.next();
                let l = (d - 1) as usize;
                let lv = levels.get(&(l as u8));
                let value = counters[l]
                    .unwrap_or(lv.map_or(1, |x| x.start) as i64)
                    .clamp(0, u32::MAX as i64) as u32;
                let fmt = lv.map_or("decimal", |x| x.fmt.as_str());
                let fmt = if level.legal && fmt != "none" {
                    "decimal"
                } else {
                    fmt
                };
                s.push_str(&format_number(value, fmt));
                continue;
            }
            s.push(ch);
        }
        let s = s.trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

fn format_number(n: u32, fmt: &str) -> String {
    match fmt {
        "lowerLetter" => letters(n, b'a'),
        "upperLetter" => letters(n, b'A'),
        "lowerRoman" => roman(n).to_lowercase(),
        "upperRoman" => roman(n),
        "decimalZero" if n < 10 => format!("0{n}"),
        "none" => String::new(),
        "ordinal" => {
            let suffix = match (n % 10, n % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{n}{suffix}")
        }
        "cardinalText" => words(n, false),
        "ordinalText" => words(n, true),
        "decimalEnclosedParen" => format!("({n})"),
        _ => n.to_string(),
    }
}

/// English number words up to 99 ("seven", "Twenty-first" style without capitals); beyond, digits.
fn words(n: u32, ordinal: bool) -> String {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const ONES_TH: [&str; 20] = [
        "zeroth",
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
    ];
    const TENS: [&str; 10] = [
        "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    const TENS_TH: [&str; 10] = [
        "",
        "",
        "twentieth",
        "thirtieth",
        "fortieth",
        "fiftieth",
        "sixtieth",
        "seventieth",
        "eightieth",
        "ninetieth",
    ];
    let n = n as usize;
    match n {
        0..=19 => (if ordinal { ONES_TH[n] } else { ONES[n] }).to_string(),
        20..=99 if n.is_multiple_of(10) => (if ordinal {
            TENS_TH[n / 10]
        } else {
            TENS[n / 10]
        })
        .to_string(),
        20..=99 => format!(
            "{}-{}",
            TENS[n / 10],
            if ordinal {
                ONES_TH[n % 10]
            } else {
                ONES[n % 10]
            }
        ),
        _ => n.to_string(),
    }
}

/// Word's letter numbering repeats the letter: a..z, aa..zz, aaa..
fn letters(n: u32, base: u8) -> String {
    if n == 0 {
        return "0".into();
    }
    let ch = (base + ((n - 1) % 26) as u8) as char;
    std::iter::repeat_n(ch, ((n - 1) / 26 + 1).min(64) as usize).collect()
}

pub fn roman_lower(n: u32) -> String {
    roman(n).to_lowercase()
}

fn roman(mut n: u32) -> String {
    if n == 0 || n >= 4000 {
        return n.to_string();
    }
    let table = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    for (v, r) in table {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn number_formats() {
        assert_eq!(letters(1, b'a'), "a");
        assert_eq!(letters(27, b'a'), "aa");
        assert_eq!(roman(14), "XIV");
        assert_eq!(format_number(4, "lowerRoman"), "iv");
    }

    #[test]
    fn list_counters() {
        // Level 0: no w:start (so 0), ordinal. Level 1: never restarts. Level 2: legal numbering.
        let xml = r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:abstractNum w:abstractNumId="1">
            <w:lvl w:ilvl="0"><w:numFmt w:val="ordinal"/><w:lvlText w:val="%1"/></w:lvl>
            <w:lvl w:ilvl="1"><w:start w:val="1"/><w:lvlRestart w:val="0"/><w:numFmt w:val="lowerRoman"/><w:lvlText w:val="%1.%2"/></w:lvl>
            <w:lvl w:ilvl="2"><w:start w:val="1"/><w:isLgl/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2.%3"/></w:lvl>
          </w:abstractNum>
          <w:num w:numId="5"><w:abstractNumId w:val="1"/></w:num>
        </w:numbering>"#;
        let mut n = parse_numbering(xml, &Limits::default()).unwrap();
        let mut l = |lvl| n.label("5", lvl).unwrap();
        assert_eq!(l(0), "0th");
        assert_eq!(l(1), "0th.i");
        assert_eq!(l(0), "1st");
        assert_eq!(l(1), "1st.ii");
        assert_eq!(l(2), "1.2.1");
    }
}
