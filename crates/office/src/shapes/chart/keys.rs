//! The key of a chart: its colours and lines with their names.
use super::*;
use crate::hidden::plant;

enum Sign {
    Area(Option<Color>, Option<Stroke>),
    Line(Option<Stroke>, Option<Mark>),
}
pub struct Keys {
    ink: Ink,
    entries: Vec<(Vec<String>, Sign, Point)>,
    face: Option<Color>,
    edge: Option<Stroke>,
    place: Rect,
    /// What is left for the rest.
    pub left: Rect,
}
pub fn keys(
    making: &Making<'_>,
    node: &Node,
    groups: &[Group<'_>],
    room: Rect,
    size: Point,
) -> Keys {
    let ink = making.ink(Some(node), &making.base);
    let gone: Vec<usize> = node
        .all("legendEntry")
        .filter(|e| on(e, "delete") == Some(true))
        .filter_map(|e| Some(num(e, "idx")? as usize))
        .collect();
    let side = val(node, "legendPos").unwrap_or("r");
    let beside = matches!(side, "l" | "r" | "tr");
    let mut all: Vec<(String, Sign)> = Vec::new();
    let mut count = 0;
    for g in groups {
        let mut own = Vec::new();
        if by_point(g) {
            let Some(s) = g.series.first() else { continue };
            for i in 0..s.values.len().min(200) {
                let name = s
                    .groups
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| (i + 1).to_string());
                let (face, edge) = making.dressed(g, s, i);
                own.push((name, Sign::Area(face, edge)));
            }
        } else {
            for s in &g.series {
                let name = if s.name.is_empty() {
                    format!("Series{}", s.index + 1)
                } else {
                    s.name.clone()
                };
                let sign = match g.kind {
                    Kind::Line | Kind::Dots => Sign::Line(making.along(g, s), making.mark(g, s)),
                    _ => {
                        let (face, edge) = making.dressed(g, s, usize::MAX);
                        Sign::Area(face, edge)
                    }
                };
                own.push((name, sign));
            }
        }
        own.retain(|_| {
            count += 1;
            !gone.contains(&(count - 1))
        });
        // Beside a pile the names stand in the order of the pile, from the top.
        if beside && g.pile != Pile::Beside && val(g.node, "barDir") != Some("bar") {
            own.reverse();
        }
        all.extend(own);
    }
    all.truncate(100);
    let sign = if all.iter().any(|e| matches!(e.1, Sign::Line(..))) {
        ink.size * 2.4
    } else {
        ink.size
    };
    let high = ink.size * LINE;
    let own = placed(Some(node), size);
    let given = own.and_then(|o| o.2).filter(|w| *w > 1.0);
    let most = given
        .unwrap_or(if beside { size.0 * 0.4 } else { room.w })
        .max(20.0);
    let widest = all.iter().map(|e| wide(&e.0, ink.size));
    let widest = widest.fold(0.0, f64::max) + sign + GAP;
    // A list beside the chart stays a list; side by side where there is room.
    let list = beside && given.is_none_or(|g| g < 2.0 * widest);
    let laid = |most: f64, rows: bool| {
        let mut entries = Vec::new();
        let mut at = (0.0, 0.0);
        let mut long = 0.0_f64;
        let mut row = 0.0_f64;
        for (name, _) in &all {
            let lines = broken(name, (most - sign - GAP).max(ink.size * 3.0), ink.size);
            let w = lines.iter().map(|l| wide(l, ink.size)).fold(0.0, f64::max) + sign + GAP;
            let h = high * lines.len().max(1) as f64;
            if at.0 > 0.0 && (rows || at.0 + w > most) {
                at = (0.0, at.1 + row + if rows { ink.size * 0.3 } else { 0.0 });
                row = 0.0;
            }
            entries.push((lines, at));
            long = long.max(at.0 + w);
            at.0 += w + ink.size;
            row = row.max(h);
        }
        (entries, long, at.1 + row)
    };
    let mut own_way = laid(most, list);
    // Letters are not quite as wide here as where the frame was made: rather a little wider than
    // it than in more rows than it has room for.
    if let Some(h) = own.and_then(|o| o.3).filter(|_| given.is_some()) {
        let fits = |way: &(_, f64, f64)| way.2 <= h * 1.15 || plant("slides-chart-legend-broken");
        if !fits(&own_way) {
            let wider = [1.0, 1.1, 1.2, 1.35, 1.5].map(|more| laid(most * more, false));
            own_way = wider.into_iter().find(fits).unwrap_or(own_way);
        }
    }
    let (entries, long, tall) = own_way;
    let entries = entries.into_iter().zip(all);
    let entries: Vec<_> = entries.map(|((l, at), (_, key))| (l, key, at)).collect();
    let (mut left, over) = (room, on(node, "overlay") == Some(true));
    let mut place = Rect {
        x: 0.0,
        y: 0.0,
        w: long,
        h: tall,
    };
    (place.x, place.y) = match side {
        "l" => (room.x, room.y + (room.h - tall) / 2.0),
        "t" => (room.x + (room.w - long) / 2.0, room.y),
        "b" => (room.x + (room.w - long) / 2.0, room.y + room.h - tall),
        "tr" => (room.x + room.w - long, room.y),
        _ => (room.x + room.w - long, room.y + (room.h - tall) / 2.0),
    };
    let by_hand = own.is_some_and(|o| o.0.is_some() && o.1.is_some());
    if let Some((x, y, w, h)) = own {
        // In the middle of the frame it was given.
        let mid = |from: Option<f64>, given: Option<f64>, own: f64, usual: f64| {
            from.map_or(usual, |f| f + given.map_or(0.0, |g| (g - own) / 2.0))
        };
        place.x = mid(x, w, long, place.x).max(x.unwrap_or(0.0).min(GAP));
        place.y = mid(y, h.map(|h| h.max(tall)), tall, place.y);
        place.y = place.y.min((size.1 - tall - GAP).max(0.0));
        if !plant("slides-chart-legend-over-the-edge") {
            place.x = place.x.min((size.0 - long - GAP).max(0.0));
        }
    }
    if !over && !entries.is_empty() {
        let away = GAP * 2.0;
        let sides = [
            room.less((place.x + long + away - room.x).max(0.0), 0.0, 0.0, 0.0),
            room.less(0.0, (place.y + tall + away - room.y).max(0.0), 0.0, 0.0),
            room.less(0.0, 0.0, (room.x + room.w - place.x + away).max(0.0), 0.0),
            room.less(0.0, 0.0, 0.0, (room.y + room.h - place.y + away).max(0.0)),
        ];
        left = if by_hand && !plant("slides-chart-legend-room-by-name") {
            // Somebody moved it: the rest has the largest part it leaves free, or all of it
            // where it stands in the middle.
            let space = |r: &Rect| r.w.clamp(0.0, room.w) * r.h.clamp(0.0, room.h);
            let most = sides
                .into_iter()
                .max_by(|a, b| space(a).total_cmp(&space(b)));
            most.filter(|r| space(r) >= room.w * room.h * 0.55)
                .unwrap_or(room)
        } else {
            match side {
                "l" => room.less(long + away, 0.0, 0.0, 0.0),
                "t" => room.less(0.0, tall + away, 0.0, 0.0),
                "b" => room.less(0.0, 0.0, 0.0, tall + away),
                _ => room.less(0.0, 0.0, long + away, 0.0),
            }
        };
    }
    let props = node.kid("spPr");
    let (face, edge) = (making.face(props, None), making.stroke(props, None));
    Keys {
        ink,
        entries,
        face,
        edge,
        place,
        left,
    }
}
impl Keys {
    pub fn frame(&self) -> Option<Rect> {
        let frame = self.place.less(-GAP, -GAP / 2.0, -GAP, -GAP / 2.0);
        (!self.entries.is_empty()).then_some(frame)
    }
    pub fn draw(self, making: &mut Making<'_>) {
        let frame = self.place.less(-GAP, -GAP / 2.0, -GAP, -GAP / 2.0);
        making.rect(frame, self.face, self.edge);
        let (size, high) = (self.ink.size, self.ink.size * LINE);
        for (lines, sign, at) in self.entries {
            let (x, y) = (self.place.x + at.0, self.place.y + at.1);
            let from = match sign {
                Sign::Area(face, edge) => {
                    let own = size * 0.6;
                    let r = Rect {
                        x: x + size * 0.1,
                        y: y + (high - own) / 2.0,
                        w: own,
                        h: own,
                    };
                    making.rect(r, face, edge);
                    x + size
                }
                Sign::Line(line, mark) => {
                    let (y, long) = (y + high / 2.0, size * 2.2);
                    if line.is_some() {
                        making.line((x, y), (x + long, y), line);
                    }
                    if let Some(m) = mark {
                        making.marked(&m, (x + long / 2.0, y));
                    }
                    x + size * 2.4
                }
            };
            for (i, l) in lines.iter().enumerate() {
                making.text(
                    l,
                    (from + GAP / 2.0, y + high * (i as f64 + 0.5)),
                    0,
                    &self.ink,
                    0.0,
                );
            }
        }
    }
}
