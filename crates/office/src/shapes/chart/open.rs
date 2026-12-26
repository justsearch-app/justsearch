//! A chart of an OpenDocument file (1.3, part 3, 11), told in the words Excel uses for its charts,
//! so that both are drawn by one hand. Its values stand in a table the chart brings along.
mod styles;

use super::super::tree::Node;
use crate::hidden::plant;
use crate::units::length;
use std::cell::Cell;
use std::collections::HashMap;
use styles::{Styles, layout, spoken};

/// Cells of its table, points of all series together, and columns of the table or series.
const POINTS: usize = 20_000;
const TOLD: usize = 100_000;
const COLUMNS: usize = 300;
/// The colours LibreOffice gives one series after the other.
const COLORS: [&str; 12] = [
    "004586", "FF420E", "FFD320", "579D1C", "7E0021", "83CAFF", "314004", "AECF00", "4B1F6F",
    "FF950E", "C5000B", "0084D1",
];

/// The table a chart brings along: its cells by row and column.
struct Table<'a> {
    rows: Vec<Vec<&'a Node>>,
    heads: usize,
    /// Its rows and columns have changed places.
    lying: bool,
    /// Which cells of the sheet stand from which cell of it on.
    from: HashMap<String, (usize, usize)>,
}
impl<'a> Table<'a> {
    fn read(chart: &'a Node) -> Self {
        let mut own = Self {
            rows: Vec::new(),
            heads: 0,
            lying: false,
            from: HashMap::new(),
        };
        let Some(table) = chart.kid("table") else {
            return own;
        };
        let mut left = POINTS;
        for (holder, head) in [("table-header-rows", true), ("table-rows", false)] {
            for row in table.all(holder).flat_map(|h| h.all("table-row")) {
                let mut cells = Vec::new();
                for cell in row.kids.iter().filter(|k| k.name.ends_with("table-cell")) {
                    let again = cell.r("number-columns-repeated");
                    let again = again.and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                    let at = (own.rows.len(), cells.len());
                    if let Some(desc) = cell.at(&["g", "desc"]) {
                        own.from.entry(desc.text.trim().to_owned()).or_insert(at);
                    }
                    let room = COLUMNS - cells.len();
                    cells.extend(std::iter::repeat_n(cell, again.min(room)));
                }
                left = left.saturating_sub(cells.len() + 1);
                if left == 0 {
                    return own;
                }
                own.rows.push(cells);
                own.heads += usize::from(head);
            }
        }
        own
    }
    /// The same for a chart whose series stand in rows.
    fn turned(mut self, plot: &Node, styles: &Styles<'_>, chart: &Node) -> Self {
        let rows = styles.chart(plot, "series-source") == Some("rows");
        if !rows || plant("open-chart-rows-as-columns") {
            return self;
        }
        let long = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let rows = 0..long;
        let rows = rows.map(|c| self.rows.iter().filter_map(|r| r.get(c).copied()).collect());
        self.rows = rows.collect();
        for at in self.from.values_mut() {
            *at = (at.1, at.0);
        }
        self.lying = true;
        let heads = chart.at(&["table", "table-header-columns"]);
        self.heads = heads.map_or(0, |h| h.kids.len());
        self
    }
    /// The cell an address begins with, and the last row of it where it names this table.
    fn find(&self, address: &str) -> Option<(usize, usize, usize)> {
        let last = self.rows.len().checked_sub(1)?;
        if let Some((row, column)) = self.from.get(address.trim()) {
            return Some((*row, *column, last));
        }
        let own = address.trim().replace('$', "");
        let own = own.strip_prefix("local-table.")?;
        let (first, end) = own.split_once(':').unwrap_or((own, own));
        let cell = |text: &str| {
            let text = text.rsplit('.').next()?;
            let at = text.find(|c: char| c.is_ascii_digit())?;
            let column = text[..at].bytes().try_fold(0_usize, |n, b| {
                let letter = b.is_ascii_uppercase().then(|| usize::from(b - b'A') + 1)?;
                (n < COLUMNS).then_some(n * 26 + letter)
            })?;
            let row = text[at..].parse::<usize>().ok()?;
            Some((row.checked_sub(1)?, column.checked_sub(1)?))
        };
        let (mut first, mut end) = (cell(first)?, cell(end)?);
        if self.lying {
            (first, end) = ((first.1, first.0), (end.1, end.0));
        }
        Some((first.0, first.1, end.0.min(last)))
    }
    fn column(&self, (row, column, end): (usize, usize, usize)) -> Vec<Option<&'a Node>> {
        let rows = self.rows.get(row..=end).unwrap_or_default();
        rows.iter().map(|r| r.get(column).copied()).collect()
    }
}
fn number(cell: &Node) -> Option<String> {
    let v: f64 = cell.r("value")?.parse().ok()?;
    v.is_finite().then(|| v.to_string())
}
fn saved(kind: &str, all: impl ExactSizeIterator<Item = Option<String>>, code: &str) -> Node {
    let mut kids = vec![
        Node::said("formatCode", code),
        Node::val("ptCount", &all.len().to_string()),
    ];
    for (i, v) in all.enumerate() {
        let point =
            v.map(|v| Node::made("pt", vec![Node::said("v", &v)]).with("idx", &i.to_string()));
        kids.extend(point);
    }
    Node::made(kind, kids)
}

/// One kind of drawing between the same axes.
struct Group {
    kind: String,
    second: bool,
    series: Vec<Node>,
}

struct Making<'a> {
    styles: Styles<'a>,
    table: Table<'a>,
    plot: &'a Node,
    whole: (f64, f64),
    /// How many points may still be told: series can name the same cells again and again.
    left: Cell<usize>,
}

/// Nothing where it is no chart, or one of a kind that is not known here.
pub fn chart(tree: &Node) -> Option<Node> {
    let own = tree.at(&["body", "chart", "chart"])?;
    let plot = own.kid("plot-area")?;
    let side = |key| {
        own.r(key)
            .and_then(|w| length(w, None))
            .filter(|v| *v > 1.0)
    };
    let styles = Styles::read(tree);
    let making = Making {
        table: Table::read(own).turned(plot, &styles, own),
        styles,
        plot,
        whole: (
            side("width").unwrap_or(453.5),
            side("height").unwrap_or(255.1),
        ),
        left: Cell::new(TOLD),
    };
    let styles = &making.styles;
    let mut kids = Vec::new();
    let titles: Vec<_> = ["title", "subtitle"]
        .into_iter()
        .filter_map(|k| own.kid(k))
        .collect();
    match styles.title(&titles, 13.0, making.whole) {
        Some(title) => kids.push(title),
        None => kids.push(Node::val("autoTitleDeleted", "1")),
    }
    kids.push(making.plot(own.r("class")?)?);
    if let Some(legend) = own.kid("legend") {
        let side = match legend.r("legend-position") {
            Some("start") => "l",
            Some("top") => "t",
            Some("bottom") => "b",
            Some("top-end") => "tr",
            _ => "r",
        };
        let mut own = vec![
            Node::val("legendPos", side),
            layout(legend, making.whole, None),
            styles.look(legend, None),
            styles.words(legend),
        ];
        // Series that are drawn but not named there.
        let gone = plot.all("series").take(COLUMNS).enumerate();
        let gone = gone.filter(|(_, s)| s.r("hide-legend") == Some("true"));
        own.extend(gone.map(|(i, _)| {
            let idx = Node::val("idx", &i.to_string());
            Node::made("legendEntry", vec![idx, Node::val("delete", "1")])
        }));
        kids.push(Node::made("legend", own));
    }
    let all = vec![Node::made("chart", kids), styles.look(own, None)];
    Some(Node::made("chartSpace", all))
}

impl Making<'_> {
    /// Whether so many more points can be told.
    fn room(&self, points: usize) -> bool {
        let left = self.left.get().checked_sub(points);
        self.left.set(left.unwrap_or(0));
        left.is_some() || plant("open-chart-unbounded")
    }
    /// The points of a range as Excel saves them.
    fn numbers(&self, address: &str) -> Option<Node> {
        let all = self.table.column(self.table.find(address)?);
        let of = |c: Option<&Node>| number(c?);
        self.room(all.len())
            .then(|| saved("numLit", all.into_iter().map(of), "General"))
    }

    fn plot(&self, class: &str) -> Option<Node> {
        let region = self.plot.kid("coordinate-region");
        let place = match region {
            Some(region) => layout(region, self.whole, Some("inner")),
            None => layout(self.plot, self.whole, None),
        };
        let mut groups: Vec<Group> = Vec::new();
        let mut domain = None;
        for (i, s) in self.plot.all("series").take(COLUMNS).enumerate() {
            let own = s
                .r("class")
                .filter(|c| class != "chart:circle" && !c.is_empty());
            let kind = match own.unwrap_or(class) {
                "chart:bar" => "barChart",
                "chart:line" => "lineChart",
                "chart:area" => "areaChart",
                "chart:circle" => "pieChart",
                "chart:ring" => "doughnutChart",
                "chart:scatter" => "scatterChart",
                "chart:bubble" => "bubbleChart",
                _ => return None,
            };
            domain = s.kid("domain").or(domain);
            let series = self.series(i, s, kind, domain);
            let second = s.r("attached-axis") == Some("secondary-y");
            let near = groups
                .iter_mut()
                .find(|g| g.kind == kind && g.second == second);
            match near {
                Some(group) => group.series.push(series),
                None => groups.push(Group {
                    kind: kind.to_owned(),
                    second,
                    series: vec![series],
                }),
            }
        }
        let mut kids = vec![place];
        let lying = self.styles.on(self.plot, "vertical") == Some(true);
        let dots = groups
            .iter()
            .any(|g| matches!(&*g.kind, "scatterChart" | "bubbleChart"));
        for group in groups {
            kids.push(self.group(group, lying));
        }
        for name in ["primary-x", "primary-y", "secondary-y"] {
            let own = self.plot.all("axis").find(|a| a.r("name") == Some(name));
            kids.push(self.axis(own, name, lying, dots));
        }
        kids.extend(self.plot.kid("wall").map(|w| self.styles.look(w, None)));
        Some(Node::made("plotArea", kids))
    }

    fn group(&self, group: Group, lying: bool) -> Node {
        let plot = |key| self.styles.on(self.plot, key) == Some(true);
        let pile = if plot("percentage") {
            "percentStacked"
        } else if plot("stacked") {
            "stacked"
        } else {
            "standard"
        };
        let mut kids = Vec::new();
        let round = matches!(&*group.kind, "pieChart" | "doughnutChart");
        kids.push(Node::val("varyColors", if round { "1" } else { "0" }));
        if round {
            let first = self.styles.chart(self.plot, "angle-offset");
            let first = first.and_then(|v| v.trim_end_matches("deg").parse::<f64>().ok());
            let first = first.filter(|v| v.is_finite()).unwrap_or(90.0);
            kids.push(Node::val(
                "firstSliceAng",
                &(90.0 - first).rem_euclid(360.0).to_string(),
            ));
            // Slices follow each other against the clock unless the upright axis is turned round.
            let mut axes = self.plot.all("axis");
            let up = axes.find(|a| a.r("name") == Some("primary-y"));
            let turned = up.and_then(|a| self.styles.on(a, "reverse-direction"));
            let left = turned != Some(true) && !plant("open-chart-pie-turned");
            kids.push(Node::val("leftwards", if left { "1" } else { "0" }));
        } else {
            kids.push(Node::val("grouping", pile));
        }
        let second = if group.second {
            "secondary-y"
        } else {
            "primary-y"
        };
        if group.kind == "barChart" {
            kids.push(Node::val("barDir", if lying { "bar" } else { "col" }));
            let axis = self.plot.all("axis").find(|a| a.r("name") == Some(second));
            let own = |key| axis.and_then(|a| self.styles.chart(a, key));
            let piled = if pile == "standard" { "0" } else { "100" };
            kids.push(Node::val("gapWidth", own("gap-width").unwrap_or("100")));
            kids.push(Node::val("overlap", own("overlap").unwrap_or(piled)));
        }
        kids.extend(group.series);
        kids.extend(["primary-x", second].map(|id| Node::val("axId", id)));
        Node::made(&group.kind, kids)
    }

    fn axis(&self, own: Option<&Node>, name: &str, lying: bool, dots: bool) -> Node {
        let along = name == "primary-x";
        let place = match (along != lying, name) {
            (true, "primary-x") | (true, _) if along || lying => "b",
            (_, "secondary-y") => "r",
            _ => "l",
        };
        let kind = if along && !dots { "catAx" } else { "valAx" };
        let mut kids = vec![Node::val("axId", name), Node::val("axPos", place)];
        let Some(own) = own else {
            kids.push(Node::val("delete", "1"));
            return Node::made(kind, kids);
        };
        let s = &self.styles;
        // One that is not shown has no labels either.
        let line = s.on(own, "visible") != Some(false) || plant("open-chart-hidden-axis-shown");
        let labels = line && s.on(own, "display-label") == Some(true);
        kids.push(Node::val("delete", if line { "0" } else { "1" }));
        let mut scale = Vec::new();
        for (key, to) in [("minimum", "min"), ("maximum", "max")] {
            scale.extend(s.chart(own, key).map(|v| Node::val(to, v)));
        }
        if s.on(own, "logarithmic") == Some(true) {
            scale.push(Node::val("logBase", "10"));
        }
        if s.on(own, "reverse-direction") == Some(true) {
            scale.push(Node::val("orientation", "maxMin"));
        }
        kids.push(Node::made("scaling", scale));
        kids.extend(
            s.chart(own, "interval-major")
                .map(|v| Node::val("majorUnit", v)),
        );
        for (class, to) in [("major", "majorGridlines"), ("minor", "minorGridlines")] {
            let grid = own
                .all("grid")
                .find(|g| g.r("class").unwrap_or("major") == class);
            kids.extend(grid.map(|g| Node::made(to, vec![s.look(g, None)])));
        }
        let titles: Vec<_> = own.kid("title").into_iter().collect();
        kids.extend(s.title(&titles, 9.0, self.whole));
        if let Some(code) = s.code(own) {
            let own = Node::made("numFmt", Vec::new()).with("formatCode", code);
            kids.push(own.with("sourceLinked", "0"));
        }
        let marks = |key| s.on(own, key);
        let marks = match (
            marks("tick-marks-major-inner"),
            marks("tick-marks-major-outer"),
        ) {
            (Some(true), Some(true)) => "cross",
            (Some(true), _) => "in",
            (_, Some(false)) => "none",
            _ => "out",
        };
        kids.push(Node::val("majorTickMark", marks));
        let beside = match s.chart(own, "axis-label-position") {
            _ if !labels => "none",
            Some("outside-start") => "low",
            Some("outside-end") => "high",
            _ => "nextTo",
        };
        kids.push(Node::val("tickLblPos", beside));
        kids.push(if line {
            s.look(own, None)
        } else {
            let none = Node::made("ln", vec![Node::made("noFill", Vec::new())]);
            Node::made("spPr", vec![none])
        });
        kids.push(s.words(own));
        kids.push(match s.chart(own, "axis-position") {
            Some("end") => Node::val("crosses", "max"),
            Some("start") => Node::val("crosses", "min"),
            Some(v) if v != "0" && v.parse::<f64>().is_ok() => Node::val("crossesAt", v),
            None if name == "secondary-y" => Node::val("crosses", "max"),
            _ => Node::val("crosses", "autoZero"),
        });
        Node::made(kind, kids)
    }

    fn series(&self, i: usize, own: &Node, kind: &str, domain: Option<&Node>) -> Node {
        let s = &self.styles;
        let usual = COLORS[i % COLORS.len()];
        let mut kids = vec![
            Node::val("idx", &i.to_string()),
            Node::val("order", &i.to_string()),
            s.look(own, Some(usual)),
        ];
        let name = own.r("label-cell-address").and_then(|a| self.table.find(a));
        let name = name.and_then(|(row, column, _)| self.table.rows.get(row)?.get(column).copied());
        if let Some(name) = name {
            let text = name.kid("p").map_or_else(String::new, spoken);
            kids.push(Node::made("tx", vec![Node::said("v", &text)]));
        }
        let values = own.r("values-cell-range-address").unwrap_or_default();
        let values = self.numbers(values);
        let domains = |n: &Node| {
            let own = n.r("cell-range-address").unwrap_or_default();
            self.numbers(own).map(|v| v.kids)
        };
        let dots = matches!(kind, "scatterChart" | "bubbleChart");
        let mut across = domain.into_iter().flat_map(domains);
        if kind == "bubbleChart" {
            // The first place it names is the height, the second one the width.
            let mut all = own.all("domain").filter_map(domains);
            let lit = |k| vec![Node::made("numLit", k)];
            kids.extend(all.next().map(|k| Node::made("yVal", lit(k))));
            kids.extend(all.next().map(|k| Node::made("xVal", lit(k))));
            kids.extend(values.map(|v| Node::made("bubbleSize", vec![v])));
        } else if dots {
            let lit = across.next().map(|k| Node::made("numLit", k));
            kids.extend(lit.map(|l| Node::made("xVal", vec![l])));
            kids.extend(values.map(|v| Node::made("yVal", vec![v])));
        } else {
            kids.extend(self.names().map(|n| Node::made("cat", vec![n])));
            kids.extend(values.map(|v| Node::made("val", vec![v])));
        }
        if matches!(kind, "lineChart" | "scatterChart") {
            kids.push(self.marker(own));
            let curve = s.chart(self.plot, "interpolation");
            let curve = curve.is_some_and(|v| !matches!(v, "none" | "straight"));
            kids.push(Node::val("smooth", if curve { "1" } else { "0" }));
        }
        self.points(own, matches!(kind, "pieChart" | "doughnutChart"), &mut kids);
        Node::made("ser", kids)
    }

    /// The names of the groups: the first column of the table.
    fn names(&self) -> Option<Node> {
        let table = &self.table;
        let has = self.plot.r("data-source-has-labels");
        let categories = self.plot.all("axis").any(|a| a.kid("categories").is_some());
        if !categories && matches!(has, None | Some("none" | "row")) {
            return None;
        }
        let last = table.rows.len().checked_sub(1)?;
        let all = table.column((table.heads, 0, last));
        if !self.room(all.len()) {
            return None;
        }
        let axis = self
            .plot
            .all("axis")
            .find(|a| a.r("name") == Some("primary-x"));
        let code = axis.and_then(|a| self.styles.code(a)).unwrap_or("General");
        if all.iter().flatten().all(|c| c.r("value").is_some()) {
            return Some(saved("numLit", all.iter().map(|c| number((*c)?)), code));
        }
        let words = |c: &Option<&Node>| Some(spoken((*c)?));
        Some(saved("strLit", all.iter().map(words), ""))
    }

    fn marker(&self, own: &Node) -> Node {
        let s = &self.styles;
        let get = |key| s.chart(own, key).or_else(|| s.chart(self.plot, key));
        let symbol = match (get("symbol-type"), get("symbol-name")) {
            (Some("named-symbol"), Some(name)) => match name {
                "square" | "diamond" | "circle" | "star" | "x" | "plus" => name,
                "arrow-up" | "arrow-down" | "arrow-left" | "arrow-right" => "triangle",
                "asterisk" => "star",
                "horizontal-bar" => "dash",
                _ => "square",
            },
            (Some("automatic"), _) => "auto",
            _ => "none",
        };
        let mut kids = vec![Node::val("symbol", symbol)];
        let size = get("symbol-width").and_then(|w| length(w, None));
        kids.extend(size.map(|v| Node::val("size", &v.to_string())));
        Node::made("marker", kids)
    }

    /// Points with a look of their own, and what is written at them.
    fn points(&self, own: &Node, round: bool, to: &mut Vec<Node>) {
        let s = &self.styles;
        let mut labels = Vec::new();
        let mut at = 0;
        for p in own.all("data-point") {
            let again = p.r("repeated").and_then(|v| v.parse::<usize>().ok());
            for _ in 0..again.unwrap_or(1).min(POINTS - at) {
                if !self.room(1) {
                    return;
                }
                let idx = Node::val("idx", &at.to_string());
                let usual = round.then(|| COLORS[at % COLORS.len()]);
                if s.of(p)
                    .is_some_and(|s| s.kid("graphic-properties").is_some())
                    || round
                {
                    to.push(Node::made("dPt", vec![idx.clone(), s.look(p, usual)]));
                }
                let said = p.kid("data-label").and_then(|l| l.kid("p"));
                let text = said.map(spoken).filter(|t| !t.trim().is_empty());
                if s.chart(p, "data-label-number").is_some() || text.is_some() {
                    let mut kids = self.labels(p);
                    kids.push(idx);
                    if let Some(text) = text {
                        let run = Node::made("r", vec![said_text(&text)]);
                        let look = Node::made("pPr", vec![s.letters(p, 10.0)]);
                        let rich = Node::made("rich", vec![Node::made("p", vec![look, run])]);
                        kids.push(Node::made("tx", vec![rich]));
                    }
                    labels.push(Node::made("dLbl", kids));
                }
                at += 1;
            }
            if at >= POINTS {
                break;
            }
        }
        if round && own.kid("data-point").is_none() {
            for (i, c) in COLORS.iter().enumerate() {
                let fill = Node::made("solidFill", vec![Node::val("srgbClr", c)]);
                let look = Node::made("spPr", vec![fill]);
                to.push(Node::made(
                    "dPt",
                    vec![Node::val("idx", &i.to_string()), look],
                ));
            }
        }
        labels.extend(self.labels(own));
        to.push(Node::made("dLbls", labels));
    }
    fn labels(&self, own: &Node) -> Vec<Node> {
        let s = &self.styles;
        let number = s.chart(own, "data-label-number").unwrap_or("none");
        let shown = |name, on: bool| Node::val(name, if on { "1" } else { "0" });
        let mut kids = vec![
            shown(
                "showVal",
                matches!(number, "value" | "value-and-percentage"),
            ),
            shown(
                "showPercent",
                matches!(number, "percentage" | "value-and-percentage"),
            ),
            shown("showCatName", s.on(own, "data-label-text") == Some(true)),
            shown("showSerName", s.on(own, "data-label-series") == Some(true)),
            s.words(own),
        ];
        let place = s.chart(own, "label-position").and_then(|v| {
            Some(match v {
                "center" => "ctr",
                "outside" => "outEnd",
                "inside" => "inEnd",
                "near-origin" => "inBase",
                "top" => "t",
                "bottom" => "b",
                "left" => "l",
                "right" => "r",
                _ => return None,
            })
        });
        kids.extend(place.map(|p| Node::val("dLblPos", p)));
        if let Some(code) = s.code(own) {
            let own = Node::made("numFmt", Vec::new()).with("formatCode", code);
            kids.push(own.with("sourceLinked", "0"));
        }
        let style = s.of(own).and_then(|o| o.kid("chart-properties"));
        let between = style.and_then(|p| p.at(&["label-separator", "p"]));
        kids.extend(between.map(|b| Node::said("separator", &spoken(b))));
        kids
    }
}
fn said_text(text: &str) -> Node {
    Node::said("t", text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(n: &Node) -> usize {
        1 + n.kids.iter().map(size).sum::<usize>()
    }

    #[test]
    fn series_that_name_the_same_cells_again_and_again_have_an_end() {
        let row = r#"<table-row><table-cell office:value="1"/><table-cell office:value="2"/></table-row>"#;
        let series = r#"<series table:values-cell-range-address="local-table.B1:.B5000"/>"#;
        let text = format!(
            r#"<document-content><body><chart><chart chart:class="chart:line"><plot-area chart:data-source-has-labels="column">{}</plot-area><table><table-rows>{}</table-rows></table></chart></chart></body></document-content>"#,
            series.repeat(250),
            row.repeat(5_000),
        );
        let tree = Node::read(&text, &crate::Limits::default()).unwrap();
        let size = size(&chart(&tree).unwrap());
        assert!((TOLD..TOLD * 3).contains(&size), "{size}");
    }
}
