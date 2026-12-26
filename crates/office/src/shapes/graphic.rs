//! What a frame holds: a table, a chart, a diagram or something from another program.
use super::layer::{Layer, Making, drawn};
use super::paint::Look;
use super::place::{Group, Place, at};
use super::store::Part;
use super::tree::Node;
use super::{chart, lost, rounded, table};
use crate::hidden::plant;
use serde_json::{Value, json};

impl<'a> Layer<'a> {
    /// A table, a chart, SmartArt or something from another program.
    pub fn framed(&self, s: &'a Node, groups: &[Group], making: &mut Making<'_>) {
        let chain = self.framed_after(s);
        let own = s
            .kid("xfrm")
            .and_then(Place::read)
            .or_else(|| Self::place(None, &chain));
        let Some(place) = own.map(|p| p.within(groups)).filter(Place::sound) else {
            return;
        };
        if let Some(data) = s.at(&["graphic", "graphicData"]) {
            self.data(data, &place, groups, making);
        }
    }

    pub fn data(&self, data: &'a Node, place: &Place, groups: &[Group], making: &mut Making<'_>) {
        if let Some(table) = data.kid("tbl") {
            let made = table::table(table, self, &mut making.letters);
            making.items.push(json!({
                "at": at(place), "turn": 0.0, "flip": [false, false], "paths": [], "table": made,
            }));
        } else if let Some(ids) = data.kid("relIds") {
            // Which drawing belongs to which data is only said inside the data; the usual slide has
            // one, and several come in the same order.
            let data = ids
                .r("dm")
                .and_then(|id| self.part.link(id))
                .unwrap_or_default();
            let digits = |s: &str| {
                s.chars()
                    .rev()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
            };
            let drawing = making
                .drawings
                .iter()
                .filter(|(_, d)| d.tree.kid("spTree").is_some())
                .collect::<Vec<_>>();
            let drawing = drawing
                .iter()
                .find(|(n, _)| digits(n) == digits(data))
                .or_else(|| drawing.first().filter(|_| drawing.len() == 1));
            if let Some(drawing) = drawing.map(|d| d.1.clone())
                && let Some(tree) = drawing.tree.kid("spTree")
            {
                let mut all = groups.to_vec();
                all.push(Group {
                    own: Place {
                        turn: 0.0,
                        flip: (false, false),
                        ..*place
                    },
                    from: (0.0, 0.0),
                    scale: (1.0, 1.0),
                });
                let inner = Layer {
                    part: &drawing,
                    look: Look {
                        theme: self.look.theme,
                        map: self.look.map,
                    },
                    behind: Vec::new(),
                    styles: self.styles,
                    defaults: self.defaults,
                    tables: self.tables,
                    number: self.number,
                };
                let before = making.items.len();
                inner.shapes(&tree.kids, false, &all[groups.len()..], None, making);
                if making.items.len() > before {
                    return;
                }
            }
            let words = making.drawings.get(data).map(|d| lost::diagram(&d.tree));
            lost(place, "diagram", words.unwrap_or_default(), making);
        } else if let Some(chart) = data.kid("chart") {
            let part = chart.r("id").and_then(|id| self.part.link(id));
            let part = part.and_then(|n| making.drawings.get(n)).cloned();
            if let Some(part) = &part
                && self.chart(part, place, making)
            {
                return;
            }
            let words = part.map(|c| lost::chart(&c.tree));
            lost(place, "chart", words.unwrap_or_default(), making);
        } else if let Some(shown) = data.deep("pic") {
            self.picture(shown, groups, making);
        } else {
            lost(place, "object", Vec::new(), making);
        }
    }

    /// A chart, with what somebody put on it. False where it can't be drawn.
    pub fn chart(&self, chart: &Part, place: &Place, making: &mut Making<'_>) -> bool {
        let beside = |kind| {
            let name = chart.of_kind(kind)?;
            making.drawings.get(name).cloned()
        };
        let (theme, shapes) = (beside("/themeOverride"), beside("/chartUserShapes"));
        let theme = theme
            .filter(|_| !plant("slides-chart-colours-lost"))
            .map(|t| self.look.theme.with(&t.tree));
        let look = Look {
            theme: theme.as_ref().unwrap_or(self.look.theme),
            map: self.look.map,
        };
        if making.strokes == 0 {
            return false;
        }
        let Some((drawing, weight)) =
            chart::chart(&chart.tree, &look, place.size, &mut making.letters)
        else {
            return false;
        };
        // Once one has no more room, no other is tried: working them out takes its time too.
        let left = making.strokes.checked_sub(weight);
        making.strokes = left.unwrap_or(0);
        if left.is_none() {
            return false;
        }
        let props = chart.tree.kid("spPr");
        let outer = Layer {
            part: chart,
            look,
            behind: Vec::new(),
            ..*self
        };
        let face = props.and_then(|p| outer.look.fill(p, None));
        let mut face = face.map_or(Value::Null, |f| outer.paint(f, None, making));
        let _ = drawn(&mut face);
        let (w, h) = (rounded(place.size.0), rounded(place.size.1));
        making.items.push(json!({
            "at": at(place),
            "turn": 0.0,
            "flip": [false, false],
            "paths": [{
                "d": [0.0, 0.0, 0.0, 1.0, w, 0.0, 1.0, w, h, 1.0, 0.0, h, 3.0],
                "fill": true, "light": 0.0, "line": true,
            }],
            "fill": face,
            "line": props.map_or(Value::Null, |p| outer.line(Some(p), &[], None)),
            "drawing": drawing,
        }));
        let Some(shapes) = shapes else { return true };
        let inner = Layer {
            part: &shapes,
            behind: Vec::new(),
            ..outer
        };
        for anchor in shapes
            .tree
            .kids
            .iter()
            .filter(|a| &*a.name == "relSizeAnchor")
        {
            let corner = |name| {
                let own = |k| anchor.at(&[name, k])?.text.trim().parse::<f64>().ok();
                let kept = |v: f64| v.is_finite().then(|| v.clamp(-1.0, 2.0));
                Some((kept(own("x")?)?, kept(own("y")?)?))
            };
            let (Some(a), Some(b)) = (corner("from"), corner("to")) else {
                continue;
            };
            let shape = anchor.kids.last();
            let props = shape.and_then(|s| s.kid("spPr").or_else(|| s.kid("grpSpPr")));
            let Some(own) = props.and_then(|p| Place::read(p.kid("xfrm")?)) else {
                continue;
            };
            // Its own measures may be of another size of the chart; the corners always hold.
            let size = ((b.0 - a.0) * place.size.0, (b.1 - a.1) * place.size.1);
            let middle = (
                place.middle.0 + (f64::midpoint(a.0, b.0) - 0.5) * place.size.0,
                place.middle.1 + (f64::midpoint(a.1, b.1) - 0.5) * place.size.1,
            );
            let share = |a: f64, b: f64| if b > 0.0 { a / b } else { 1.0 };
            let group = Group {
                own: Place {
                    middle,
                    size,
                    turn: 0.0,
                    flip: (false, false),
                },
                from: (
                    own.middle.0 - own.size.0 / 2.0,
                    own.middle.1 - own.size.1 / 2.0,
                ),
                scale: (share(size.0, own.size.0), share(size.1, own.size.1)),
            };
            inner.shapes(&anchor.kids, false, &[group], None, making);
        }
        true
    }
}

/// At the place of what is not drawn, what it is and the words it has.
pub(super) fn lost(place: &Place, kind: &str, words: Vec<String>, making: &mut Making<'_>) {
    if plant("slides-gap-unsaid") {
        return;
    }
    let missing = lost::missing(kind, words, &mut making.letters);
    making.items.push(json!({
        "at": at(place), "turn": 0.0, "flip": [false, false], "paths": [], "missing": missing,
    }));
}
