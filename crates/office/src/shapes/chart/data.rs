//! What a chart shows, from the values the file saved with it.
use super::super::tree::Node;
use super::super::words::letters;
use crate::format;

/// Points of one chart, and series of it.
const POINTS: usize = 20_000;
const SERIES: usize = 256;

pub struct Series<'a> {
    pub node: &'a Node,
    /// Its place among all series, which gives it its colour.
    pub index: usize,
    pub name: String,
    pub groups: Vec<String>,
    pub values: Vec<Option<f64>>,
    pub across: Vec<Option<f64>>,
    pub sizes: Vec<Option<f64>>,
    pub code: String,
    pub across_code: String,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Bar,
    Line,
    Area,
    Pie,
    Ring,
    Dots,
    Bubbles,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Pile {
    Beside,
    Stacked,
    /// Stacked, and each pile as high as the whole.
    Shares,
}
pub struct Group<'a> {
    pub node: &'a Node,
    pub kind: Kind,
    pub pile: Pile,
    pub series: Vec<Series<'a>>,
    /// Its axes by their numbers in the file.
    pub axes: Vec<&'a str>,
}

/// A number as its code says; the usual way where there is none.
pub fn shown(x: f64, code: &str, epoch: bool) -> String {
    let code = if code.trim().is_empty() {
        "General"
    } else {
        code
    };
    format::number(x, code, epoch)
}
/// The setting an element holds in `val`.
pub fn val<'a>(n: &'a Node, name: &str) -> Option<&'a str> {
    n.kid(name)?.a("val")
}
pub fn num(n: &Node, name: &str) -> Option<f64> {
    n.kid(name)?.n("val")
}
/// A switch that is on where it stands without a value.
pub fn on(n: &Node, name: &str) -> Option<bool> {
    let k = n.kid(name)?;
    Some(k.on("val").unwrap_or(true))
}

/// The saved points of a reference or of what is written in place, by their numbers.
fn points(holder: &Node, left: &mut usize) -> (Vec<Option<String>>, String) {
    let near = holder.kids.iter().find(|k| k.name.ends_with("Ref"));
    let saved = |n: &'_ Node| {
        n.kids
            .iter()
            .position(|k| k.name.ends_with("Cache") || k.name.ends_with("Lit"))
    };
    let of = near.unwrap_or(holder);
    let Some(cache) = saved(of).and_then(|i| of.kids.get(i)) else {
        return (Vec::new(), String::new());
    };
    let code = cache.kid("formatCode").map(|c| c.text.trim().to_owned());
    // Of groups in groups the inner ones stand first.
    let level = cache.kid("lvl").unwrap_or(cache);
    let count = num(cache, "ptCount").unwrap_or(0.0).max(0.0) as usize;
    let mut all = vec![None; count.min(*left)];
    for p in level.all("pt") {
        let Some(place) = p.n("idx").and_then(|i| all.get_mut(i.max(0.0) as usize)) else {
            continue;
        };
        *place = p.kid("v").map(|v| v.text.clone());
    }
    *left -= all.len();
    (all, code.unwrap_or_default())
}
fn numbers(n: Option<&Node>, left: &mut usize) -> (Vec<Option<f64>>, String) {
    let Some(n) = n else {
        return (Vec::new(), String::new());
    };
    let (all, code) = points(n, left);
    let of = |v: Option<String>| {
        v?.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && v.abs() < 1e15)
    };
    (all.into_iter().map(of).collect(), code)
}
/// Groups by name; numbers and days among them as the file shows them.
fn names(n: Option<&Node>, epoch: bool, left: &mut usize) -> Vec<String> {
    let Some(n) = n else { return Vec::new() };
    let (all, code) = points(n, left);
    let told = n.kid("numRef").is_some() || n.kid("numLit").is_some();
    all.into_iter()
        .map(|v| {
            let v = v.unwrap_or_default();
            match v
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| told && v.is_finite())
            {
                Some(x) => shown(x, &code, epoch),
                None => v,
            }
        })
        .collect()
}

pub fn groups<'a>(plot: &'a Node, epoch: bool) -> Option<Vec<Group<'a>>> {
    let mut left = POINTS;
    let mut all = Vec::new();
    let mut count = 0;
    for node in plot.kids.iter().filter(|k| k.name.ends_with("Chart")) {
        let kind = match &*node.name {
            "barChart" | "bar3DChart" => Kind::Bar,
            "lineChart" | "line3DChart" => Kind::Line,
            "areaChart" | "area3DChart" => Kind::Area,
            "pieChart" | "pie3DChart" => Kind::Pie,
            "doughnutChart" => Kind::Ring,
            "scatterChart" => Kind::Dots,
            "bubbleChart" => Kind::Bubbles,
            _ => return None,
        };
        let pile = match val(node, "grouping") {
            Some("stacked") => Pile::Stacked,
            Some("percentStacked") => Pile::Shares,
            _ => Pile::Beside,
        };
        let mut series = Vec::new();
        for s in node.all("ser") {
            count += 1;
            if count > SERIES {
                return None;
            }
            let (values, code) = numbers(s.kid("val").or_else(|| s.kid("yVal")), &mut left);
            let (across, across_code) = numbers(s.kid("xVal"), &mut left);
            let (sizes, _) = numbers(s.kid("bubbleSize"), &mut left);
            series.push(Series {
                node: s,
                index: num(s, "idx").unwrap_or(0.0).clamp(0.0, 1000.0) as usize,
                name: s
                    .kid("tx")
                    .map(|t| {
                        let (all, _) = points(t, &mut left);
                        let said: Vec<_> = all.into_iter().flatten().collect();
                        if said.is_empty() {
                            t.kid("v").map_or_else(String::new, |v| v.text.clone())
                        } else {
                            said.join(" ")
                        }
                    })
                    .unwrap_or_default(),
                groups: names(s.kid("cat"), epoch, &mut left),
                values,
                across,
                sizes,
                code,
                across_code,
            });
            if left == 0 {
                return None;
            }
        }
        // Columns hidden in the table are left out of the chart: nothing was saved for them.
        series.retain(|s| !s.values.is_empty());
        series.sort_by_key(|s| num(s.node, "order").unwrap_or(0.0) as i64);
        // A pie shows its first series alone.
        if kind == Kind::Pie {
            series.truncate(1);
        }
        all.push(Group {
            node,
            kind,
            pile,
            series,
            axes: node.all("axId").filter_map(|a| a.a("val")).collect(),
        });
    }
    let said = all.iter().any(|g| {
        let some = |s: &Series<'_>| s.values.iter().any(Option::is_some);
        g.series.iter().any(some)
    });
    said.then_some(all)
}

/// The lines of a text written in place, or of one taken from a cell.
pub fn lines(tx: &Node) -> Vec<String> {
    if let Some(rich) = tx.kid("rich") {
        return rich.all("p").flat_map(paragraph).collect();
    }
    points(tx, &mut 200)
        .0
        .into_iter()
        .flatten()
        .flat_map(|t| t.lines().map(str::to_owned).collect::<Vec<_>>())
        .collect()
}
pub fn paragraph(p: &Node) -> Vec<String> {
    let mut all = vec![String::new()];
    for r in &p.kids {
        match &*r.name {
            "br" => all.push(String::new()),
            "r" | "fld" => {
                let text = letters(r);
                if let Some(last) = all.last_mut() {
                    last.push_str(&text.replace(['\n', '\u{b}'], " "));
                }
            }
            _ => {}
        }
    }
    all
}
