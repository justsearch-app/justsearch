//! What the styles of an open chart say.
use crate::shapes::tree::Node;
use crate::units::length;
use std::collections::HashMap;

pub fn color(text: &str) -> Option<&str> {
    let own = text.strip_prefix('#')?;
    (own.len() == 6 && own.bytes().all(|b| b.is_ascii_hexdigit())).then_some(own)
}

/// What the styles of a chart say, by their names.
pub struct Styles<'a> {
    all: HashMap<&'a str, &'a Node>,
    codes: HashMap<&'a str, String>,
}

impl<'a> Styles<'a> {
    pub fn read(tree: &'a Node) -> Self {
        let mut own = Self {
            all: HashMap::new(),
            codes: HashMap::new(),
        };
        let holders = ["styles", "automatic-styles"];
        let holders = holders.into_iter().filter_map(|k| tree.kid(k));
        for style in holders.flat_map(|h| &h.kids) {
            let Some(name) = style.r("name") else {
                continue;
            };
            if &*style.name == "style" {
                own.all.insert(name, style);
            } else if style.name.ends_with("-style") {
                own.codes.insert(name, code(style));
            }
        }
        own
    }
    pub fn of(&self, n: &Node) -> Option<&'a Node> {
        self.all.get(n.r("style-name")?).copied()
    }
    /// One setting of a kind of an element's style.
    fn get(&self, n: &Node, kind: &str, key: &str) -> Option<&'a str> {
        self.of(n)?.kid(kind)?.r(key)
    }
    pub fn chart(&self, n: &Node, key: &str) -> Option<&'a str> {
        self.get(n, "chart-properties", key)
    }
    pub fn on(&self, n: &Node, key: &str) -> Option<bool> {
        self.chart(n, key).map(|v| v == "true")
    }
    pub fn code(&self, n: &Node) -> Option<&str> {
        let name = self.of(n)?.r("data-style-name")?;
        self.codes.get(name).map(String::as_str)
    }

    /// Its area and its line. `usual` is the colour of a series that says none.
    pub fn look(&self, n: &Node, usual: Option<&str>) -> Node {
        let get = |key| self.get(n, "graphic-properties", key);
        let paint = |own: Option<&str>, share: Option<&str>| {
            let mut ink = Node::val("srgbClr", own?);
            let share = share.and_then(|v| v.strip_suffix('%')?.trim().parse::<f64>().ok());
            if let Some(share) = share.filter(|v| (0.0..100.0).contains(v)) {
                ink.kids
                    .push(Node::val("alpha", &(share * 1000.0).round().to_string()));
            }
            Some(Node::made("solidFill", vec![ink]))
        };
        let none = || Node::made("noFill", Vec::new());
        let mut kids = Vec::new();
        let area = get("fill-color").and_then(color).or(usual);
        if get("fill") == Some("none") {
            kids.push(none());
        } else {
            kids.extend(paint(area, get("opacity")));
        }
        let own = get("stroke-color").and_then(color);
        let wide = get("stroke-width").and_then(|w| length(w, None));
        if get("stroke") == Some("none") || own.is_none() && wide.is_none() && usual.is_none() {
            kids.push(Node::made("ln", vec![none()]));
        } else if own.is_some() || get("stroke").is_some() {
            let line = own.or(usual).unwrap_or("000000");
            let mut line = vec![paint(Some(line), get("stroke-opacity"))];
            if get("stroke") == Some("dash") {
                line.push(Some(Node::val("prstDash", "dash")));
            }
            let line = Node::made("ln", line.into_iter().flatten().collect());
            // The thinnest one is told as none.
            kids.push(line.with("w", &Node::long(wide.unwrap_or(0.0).max(0.5))));
        }
        Node::made("spPr", kids)
    }
    /// How its letters look.
    pub fn letters(&self, n: &Node, size: f64) -> Node {
        let get = |key| self.get(n, "text-properties", key);
        let mut kids = Vec::new();
        if let Some(own) = get("color").and_then(color) {
            kids.push(Node::made("solidFill", vec![Node::val("srgbClr", own)]));
        }
        let name = get("font-family").or_else(|| get("font-name"));
        if let Some(name) = name {
            let name = name.split(',').next().unwrap_or_default();
            let name = name.trim_matches(['\'', '"', ' ']);
            kids.push(Node::made("latin", Vec::new()).with("typeface", name));
        }
        let size = get("font-size")
            .and_then(|w| length(w, None))
            .unwrap_or(size);
        let bold = get("font-weight").is_some_and(|v| v != "normal");
        let lean = get("font-style").is_some_and(|v| v != "normal");
        Node::made("defRPr", kids)
            .with("sz", &(size * 100.0).round().to_string())
            .with("b", if bold { "1" } else { "0" })
            .with("i", if lean { "1" } else { "0" })
    }
    /// How far its words are turned, as Excel counts it.
    fn body(&self, n: &Node) -> Node {
        let turn = self.chart(n, "rotation-angle");
        let turn = turn.and_then(|v| v.trim_end_matches("deg").parse::<f64>().ok());
        let own = Node::made("bodyPr", Vec::new());
        match turn.filter(|t| t.is_finite()) {
            Some(t) => {
                let t = t.rem_euclid(360.0);
                let t = if t > 180.0 { t - 360.0 } else { t };
                own.with("rot", &(-t * 60_000.0).round().to_string())
            }
            None => own,
        }
    }
    pub fn words(&self, n: &Node) -> Node {
        let p = Node::made("p", vec![Node::made("pPr", vec![self.letters(n, 10.0)])]);
        Node::made("txPr", vec![self.body(n), p])
    }
    /// What is written over a chart or beside an axis.
    pub fn title(&self, all: &[&Node], size: f64, whole: (f64, f64)) -> Option<Node> {
        let first = *all.first()?;
        let mut rich = vec![self.body(first)];
        for own in all {
            for p in own.all("p") {
                let text = spoken(p);
                let run = Node::made("r", vec![Node::said("t", &text)]);
                let look = Node::made("pPr", vec![self.letters(own, size)]);
                rich.push(Node::made("p", vec![look, run]));
            }
        }
        let tx = Node::made("tx", vec![Node::made("rich", rich)]);
        // Of one that stands upright the file gives another corner; the middle fits as well.
        let turned = self.chart(first, "rotation-angle");
        let turned = turned.is_some_and(|v| !matches!(v, "0" | "0deg"));
        let place = (!turned).then(|| layout(first, whole, None));
        Some(Node::made(
            "title",
            [Some(tx), place].into_iter().flatten().collect(),
        ))
    }
}

/// All words within an element.
pub fn spoken(n: &Node) -> String {
    let mut all = n.text.clone();
    for k in &n.kids {
        match &*k.name {
            "s" | "tab" | "line-break" => all.push(' '),
            "g" => {}
            _ => all.push_str(&spoken(k)),
        }
    }
    all
}

/// The code of a number's form as Excel writes it.
pub fn code(style: &Node) -> String {
    let mut out = String::new();
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', ""));
    for k in &style.kids {
        let many = |key: &str, most: f64| {
            let n = k.r(key).and_then(|v| v.parse::<f64>().ok());
            n.unwrap_or(0.0).clamp(0.0, most) as usize
        };
        let two = |one: &str| match k.r("style") {
            Some("long") => one.repeat(2),
            _ => one.to_owned(),
        };
        match &*k.name {
            "number" | "scientific-number" => {
                let whole = "0".repeat(many("min-integer-digits", 20.0).max(1));
                let grouped = k.r("grouping") == Some("true");
                out.push_str(if grouped { "#,##" } else { "" });
                out.push_str(&whole);
                let places = many("decimal-places", 20.0);
                if places > 0 {
                    out.push('.');
                    let kept = many("min-decimal-places", 20.0).min(places);
                    let kept = k.r("min-decimal-places").map_or(places, |_| kept);
                    out.push_str(&"0".repeat(kept));
                    out.push_str(&"#".repeat(places - kept));
                } else if k.r("decimal-places").is_none() && style.kids.len() == 1 && !grouped {
                    return "General".into();
                }
                if &*k.name == "scientific-number" {
                    out.push_str("E+");
                    out.push_str(&"0".repeat(many("min-exponent-digits", 5.0).max(1)));
                }
            }
            "text" if &*style.name == "percentage-style" && k.text.contains('%') => out.push('%'),
            "text" | "currency-symbol" if !k.text.is_empty() => out.push_str(&quoted(&k.text)),
            "day" => out.push_str(&two("d")),
            "month" => {
                let named = k.r("textual") == Some("true");
                out.push_str(&(if named { "mm" } else { "" }.to_owned() + &two("m")));
            }
            "year" => out.push_str(&(two("yy"))),
            "day-of-week" => out.push_str(&("dd".to_owned() + &two("d"))),
            "hours" => out.push_str(&two("h")),
            "minutes" => out.push_str(&two("m")),
            "seconds" => out.push_str(&two("s")),
            "am-pm" => out.push_str("AM/PM"),
            _ => {}
        }
    }
    out
}

/// The place the file gives something, in shares of the whole.
pub fn layout(n: &Node, (w, h): (f64, f64), target: Option<&str>) -> Node {
    let own = |key: &str| n.r(key).and_then(|w| length(w, None));
    let mut kids = Vec::new();
    if let (Some(x), Some(y)) = (own("x"), own("y")) {
        kids.extend(target.map(|t| Node::val("layoutTarget", t)));
        for (key, v, by) in [
            ("x", Some(x), w),
            ("y", Some(y), h),
            ("w", own("width"), w),
            ("h", own("height"), h),
        ] {
            kids.extend(v.map(|v| Node::val(key, &(v / by).to_string())));
        }
    }
    Node::made("layout", vec![Node::made("manualLayout", kids)])
}
