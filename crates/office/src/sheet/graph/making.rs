//! An old chart told in the words of a newer one.
use super::rec::Rec;
use super::{
    AREA, FILL, FONT, FORMAT, FRAME, LABEL, LINE, POINTS, SERIES, Said, TEXT, Told, Usual,
};
use crate::hidden::plant;
use crate::shapes::tree::Node;
use crate::sheet::look::Color;
use crate::sheet::shape::{ink as ink_of, solid};
use std::collections::BTreeMap;

pub fn flag(name: &str, on: bool) -> Node {
    Node::val(name, if on { "1" } else { "0" })
}

pub struct Making<'a> {
    pub usual: &'a Usual<'a>,
    pub chart: &'a Rec,
    pub told: &'a [Told; 3],
}

impl Making<'_> {
    pub fn whole(&self) -> Option<Node> {
        let mut plot = Vec::new();
        let mut legend = None;
        let sets = self.chart.all(0x1041).take(2);
        for (second, set) in sets.enumerate() {
            self.set(set, second == 1, &mut plot)?;
            let mut groups = set.all(0x1014);
            legend = legend.or_else(|| groups.find_map(|g| g.kid(0x1015)));
        }
        let mut kids = Vec::new();
        match self.title(self.chart, 1) {
            Some(title) => kids.push(title),
            None => kids.push(Node::val("autoTitleDeleted", "1")),
        }
        kids.push(Node::made("plotArea", plot));
        if let Some(legend) = legend {
            let side = match legend.data.get(16) {
                Some(0) => "b",
                Some(1) => "tr",
                Some(2) => "t",
                Some(4) => "l",
                _ => "r",
            };
            let mut own = vec![Node::val("legendPos", side)];
            own.extend(legend.place(0).map(|at| layout(at, false)));
            own.extend(legend.kid(FRAME).map(|f| self.look(f, None)));
            own.extend(legend.kid(TEXT).map(|t| self.words(t)));
            // Series that are drawn but not named there.
            let gone = |s: &Rec| {
                s.kid(0x1043)
                    .is_some_and(|e| e.n(0) == 0xffff && e.on(2, 1))
            };
            for (i, _) in self.series().filter(|(_, s)| gone(s)) {
                let idx = Node::val("idx", &i.to_string());
                own.push(Node::made(
                    "legendEntry",
                    vec![idx, Node::val("delete", "1")],
                ));
            }
            kids.push(Node::made("legend", own));
        }
        let mut all = vec![Node::made("chart", kids)];
        all.extend(self.chart.kid(FRAME).map(|f| self.look(f, None)));
        Some(Node::made("chartSpace", all))
    }
    /// The series that are no lines through or bars at another one.
    fn series(&self) -> impl Iterator<Item = (usize, &Rec)> {
        let all = self.chart.all(0x1003).take(SERIES).enumerate();
        all.filter(|(_, s)| s.kid(0x104a).is_none())
    }

    /// Everything between one pair of axes. Nothing where a kind is not known here.
    fn set(&self, set: &Rec, second: bool, to: &mut Vec<Node>) -> Option<()> {
        if !second {
            // Without what is written beside the axes. With it, it would stand in a record behind.
            to.extend(set.place(2).map(|at| layout(at, true)));
        }
        // Once the numbers beside the second pair are taken away, all is measured by the first.
        let shown = |a: &Rec| a.n(0) == 1 && !gone(a);
        let apart = second && set.all(0x101d).any(shown);
        let ids = if apart { ["x2", "y2"] } else { ["x", "y"] };
        let mut dots = false;
        let mut lying = false;
        for group in set.all(0x1014) {
            let kind = group
                .kids
                .iter()
                .find(|k| matches!(k.kind, 0x1017..=0x101b | 0x103e..=0x1040 | 0x1061))?;
            let one = |bit| kind.on(0, bit);
            let (name, piled, shares) = match kind.kind {
                0x1017 => ("barChart", kind.on(4, 2), kind.on(4, 4)),
                0x1018 => ("lineChart", one(1), one(2)),
                0x101a => ("areaChart", one(1), one(2)),
                0x1019 if kind.n(2) > 0 => ("doughnutChart", false, false),
                0x1019 => ("pieChart", false, false),
                0x101b if kind.on(4, 1) => ("bubbleChart", false, false),
                0x101b => ("scatterChart", false, false),
                _ => return None,
            };
            dots |= kind.kind == 0x101b;
            let mut kids = vec![flag("varyColors", group.on(16, 1))];
            if kind.kind == 0x1019 {
                kids.push(Node::val("firstSliceAng", &kind.n(0).to_string()));
                kids.push(Node::val("holeSize", &kind.n(2).to_string()));
            } else {
                kids.push(Node::val(
                    "grouping",
                    match (shares, piled) {
                        (true, _) => "percentStacked",
                        (_, true) => "stacked",
                        _ => "standard",
                    },
                ));
            }
            if kind.kind == 0x1017 {
                lying |= kind.on(4, 1);
                kids.push(Node::val(
                    "barDir",
                    if kind.on(4, 1) { "bar" } else { "col" },
                ));
                kids.push(Node::val("gapWidth", &kind.n(2).to_string()));
                let over = -i32::from(kind.n(0) as i16);
                kids.push(Node::val("overlap", &over.to_string()));
            }
            let number = group.n(18);
            let mine = |s: &Rec| s.kid(0x1045).map_or(0, |g| g.n(0)) == number;
            // A pie shows the first one only, whatever order they are told to have.
            let most = if name == "pieChart" { 1 } else { SERIES };
            for (i, s) in self.series().filter(|(_, s)| mine(s)).take(most) {
                kids.push(self.one(i, s, name, group));
            }
            kids.extend(ids.map(|id| Node::val("axId", id)));
            to.push(Node::made(name, kids));
        }
        let pair = [(true, ids[0]), (false, ids[1])];
        for (along, id) in pair.into_iter().filter(|_| !second || apart) {
            to.push(self.axis(set, along, (id, second), lying, dots));
        }
        let wall = set.kids.iter().skip_while(|k| k.kind != 0x1035).nth(1);
        let wall = wall.filter(|k| k.kind == FRAME && !second);
        to.extend(wall.map(|f| self.look(f, None)));
        Some(())
    }

    fn one(&self, i: usize, s: &Rec, kind: &str, group: &Rec) -> Node {
        let lines = matches!(kind, "lineChart" | "scatterChart");
        let round = matches!(kind, "pieChart" | "doughnutChart");
        let whole = |f: &&Rec| f.n(0) == 0xffff;
        // What its series says, or else what the whole group does.
        let format = s.all(FORMAT).find(whole);
        let general = group.kid(FORMAT);
        let part = |kind| {
            let own = format.and_then(|f| f.kid(kind));
            own.or_else(|| general.and_then(|f| f.kid(kind)))
        };
        let order = format.map_or(i, |f| usize::from(f.n(4)));
        // The workbook keeps eight colours for areas and the eight after them for lines.
        let usual = |n: usize| (self.usual.color)(if lines { 32 } else { 24 } + (n % 8) as u32);
        let mut kids = vec![
            Node::val("idx", &i.to_string()),
            Node::val("order", &order.to_string()),
        ];
        kids.push(self.painted(part(LINE), part(AREA), part(FILL), usual(order), lines));
        let name = s.words(0);
        kids.extend(name.map(|name| Node::made("tx", vec![Node::said("v", &name)])));
        let many = usize::from(s.n(6)).min(POINTS);
        let own = |n: usize, kind| self.values(i, s, n, kind);
        let numbers = |n: usize, kind| {
            let code = s.code(kind).map(self.usual.code);
            let code = code.filter(|c| !matches!(&**c, "" | "General"));
            let first = || areas(s, kind).into_iter().next();
            let seen = || {
                first().and_then(|[sheet, row, _, column, _]| {
                    (self.usual.form)(sheet, u32::from(row) + 1, u32::from(column) + 1)
                })
            };
            let code = code.or_else(seen).unwrap_or_default();
            Some(numbers(&own(n, kind)?, many, &code))
        };
        let names = own(1, 2);
        let is_text = |v: &Said| matches!(v, Said::Text(_));
        let told = names.as_ref().is_some_and(|all| all.values().any(is_text));
        if matches!(kind, "scatterChart" | "bubbleChart") {
            // Places that are no numbers are counted.
            let across = numbers(1, 2).filter(|_| !told);
            kids.extend(across.map(|n| Node::made("xVal", vec![n])));
            kids.extend(numbers(0, 1).map(|n| Node::made("yVal", vec![n])));
            kids.extend(numbers(2, 3).map(|n| Node::made("bubbleSize", vec![n])));
        } else {
            let names = if told {
                names.map(|all| texts(&all, many))
            } else {
                numbers(1, 2)
            };
            kids.extend(names.map(|n| Node::made("cat", vec![n])));
            kids.extend(numbers(0, 1).map(|n| Node::made("val", vec![n])));
        }
        if lines {
            kids.push(self.marker(part(0x1009), usual(order)));
            kids.push(flag("smooth", part(0x105d).is_some_and(|f| f.on(0, 1))));
        }
        let away =
            |f: Option<&Rec>| f.map(|f| Node::val("explosion", &f.n(0).min(400).to_string()));
        kids.extend(away(part(0x100b)));
        let mut labels = Vec::new();
        for f in s.all(FORMAT).filter(|f| !whole(f)).take(POINTS) {
            let n = usize::from(f.n(0));
            let idx = || Node::val("idx", &n.to_string());
            let own = |kind| f.kid(kind);
            let lone = own(LINE).is_some() || own(AREA).is_some() || own(FILL).is_some();
            if lone {
                let color = usual(if round { n } else { order });
                let mut point = vec![idx()];
                point.push(self.painted(own(LINE), own(AREA), own(FILL), color, lines));
                point.extend(own(0x1009).map(|_| self.marker(own(0x1009), color)));
                point.extend(away(own(0x100b)));
                kids.push(Node::made("dPt", point));
            }
            // The same as all others has nothing of its own to say.
            let usual = |l: &&Rec| part(LABEL).is_none_or(|all| all.data != l.data);
            if let Some(shown) = own(LABEL).filter(usual) {
                let mut one = attached(shown);
                one.push(idx());
                labels.push(Node::made("dLbl", one));
            }
        }
        kids.push(self.labels(i, labels, part(LABEL)));
        Node::made("ser", kids)
    }

    /// The values of a series: those saved with the chart, or else those of the cells it names.
    fn values(&self, i: usize, s: &Rec, n: usize, kind: u8) -> Option<BTreeMap<u32, Said>> {
        let saved = self.told[n].get(&u32::try_from(i).ok()?);
        // Saved before anything was worked out they are nothing but zeros.
        let empty = |v: &Said| matches!(v, Said::Number(0.0));
        if let Some(saved) =
            saved.filter(|s| !s.values().all(empty) && !plant("old-chart-saved-ignored"))
        {
            return Some(saved.clone());
        }
        let only_seen = !plant("old-chart-hidden-rows-shown")
            && self.chart.kid(0x1044).is_some_and(|p| p.on(0, 2));
        let mut all = BTreeMap::new();
        let mut at = 0;
        for [sheet, top, bottom, left, right] in areas(s, kind) {
            let across = right > left && top == bottom;
            let many = if across {
                right - left
            } else {
                bottom.saturating_sub(top)
            };
            for n in 0..=u32::from(many) {
                let room = self.usual.left.get().checked_sub(1);
                if at as usize >= POINTS || room.is_none() && !plant("old-chart-unbounded") {
                    return Some(all);
                }
                self.usual.left.set(room.unwrap_or(0));
                // Of names in several columns those beside the values.
                let (row, column) = if across {
                    (u32::from(top), u32::from(left) + n)
                } else {
                    (u32::from(top) + n, u32::from(right))
                };
                if only_seen && !(self.usual.seen)(sheet, row + 1, column + 1) {
                    continue;
                }
                let said = (self.usual.cell)(sheet, row + 1, column + 1);
                all.extend(said.map(|said| (at, said)));
                at += 1;
            }
        }
        if all.is_empty() {
            // Names that are nothing but zeros are none.
            return saved.filter(|_| n != 1).cloned();
        }
        Some(all)
    }

    /// What is written at the points of a series. Texts stand beside the axes and name their point.
    fn labels(&self, i: usize, mut all: Vec<Node>, whole: Option<&Rec>) -> Node {
        let mut whole = whole.map(attached).unwrap_or_default();
        let mine = self.chart.all(TEXT).filter_map(|t| {
            let link = t.kid(0x1027)?;
            (link.n(0) == 4 && usize::from(link.n(2)) == i).then_some((t, link.n(4)))
        });
        for (t, n) in mine {
            let flags = t.n(24);
            let mut own = if flags & 0x40 != 0 {
                vec![Node::val("delete", "1")]
            } else {
                vec![
                    flag("showVal", flags & 4 != 0),
                    flag("showPercent", flags & 0x1800 != 0),
                    flag("showCatName", flags & 0x4800 != 0),
                ]
            };
            // Told once more by those programs that know more kinds of it.
            if let Some(more) = t.kid(0x086b).filter(|_| flags & 0x40 == 0) {
                let kinds = ["showSerName", "showCatName", "showVal", "showPercent"];
                let kinds = kinds.into_iter().enumerate();
                own = kinds
                    .map(|(at, key)| flag(key, more.on(12, 1 << at)))
                    .collect();
            }
            own.push(self.words(t));
            own.extend(side(t.n(28) & 15).map(|p| Node::val("dLblPos", p)));
            let code = t.all(0x1051).find(|k| k.n(0) == 0x0100 && k.on(2, 1));
            own.extend(code.map(|k| form(&(self.usual.code)(k.n(4)))));
            if n == 0xffff {
                whole = own;
                continue;
            }
            // Words of its own instead of the value.
            if let Some(text) = t.words(0).filter(|w| flags & 0x10 == 0 && !w.is_empty()) {
                own.push(Node::made("tx", vec![self.rich(t, &text)]));
            }
            let idx = Node::val("idx", &n.to_string());
            all.retain(|l| l.kid("idx").and_then(|k| k.a("val")) != idx.a("val"));
            own.push(idx);
            all.push(Node::made("dLbl", own));
        }
        all.extend(whole);
        Node::made("dLbls", all)
    }

    fn marker(&self, own: Option<&Rec>, usual: Option<Color>) -> Node {
        let Some(own) = own else {
            return Node::made("marker", vec![Node::val("symbol", "auto")]);
        };
        let symbol = match own.n(8) {
            _ if own.on(10, 1) => "auto",
            1 => "square",
            2 => "diamond",
            3 => "triangle",
            4 => "x",
            5 => "star",
            6 => "dot",
            7 => "dash",
            8 => "circle",
            9 => "plus",
            _ => return Node::made("marker", vec![Node::val("symbol", "none")]),
        };
        let mut kids = vec![Node::val("symbol", symbol)];
        let size = own.long(16) / 20;
        kids.push(Node::val("size", &size.clamp(2, 72).to_string()));
        if !own.on(10, 1) {
            let paint = |bit, at| match own.on(10, bit) {
                true => Node::made("noFill", Vec::new()),
                false => solid(told(own.long(at)).or(usual).unwrap_or(0)),
            };
            let edge = Node::made("ln", vec![paint(0x20, 0)]);
            kids.push(Node::made("spPr", vec![paint(0x10, 4), edge]));
        }
        Node::made("marker", kids)
    }

    fn axis(
        &self,
        set: &Rec,
        along: bool,
        (id, second): (&str, bool),
        lying: bool,
        dots: bool,
    ) -> Node {
        let place = match (along != lying, second) {
            (true, false) => "b",
            (true, true) => "t",
            (false, false) => "l",
            (false, true) => "r",
        };
        let kind = if along && !dots { "catAx" } else { "valAx" };
        let mut kids = vec![Node::val("axId", id), Node::val("axPos", place)];
        let own = set.all(0x101d).find(|a| a.n(0) == u16::from(!along));
        let Some(own) = own else {
            kids.push(Node::val("delete", "1"));
            return Node::made(kind, kids);
        };
        kids.push(Node::val("delete", "0"));
        let mut scale = Vec::new();
        let mut crosses = Node::val("crosses", if second { "max" } else { "autoZero" });
        if let Some(v) = own.kid(0x101f) {
            let set = |bit: u16, at| v.real(at).filter(|_| !v.on(40, bit));
            // On such an axis they are powers of ten.
            let log = v.on(40, 0x20);
            let plain = |n: f64| if log { 10_f64.powf(n) } else { n };
            for (name, n) in [("min", set(1, 0)), ("max", set(2, 8))] {
                let n = n.map(plain).filter(|n| n.is_finite());
                scale.extend(n.map(|n| Node::val(name, &n.to_string())));
            }
            kids.extend(set(4, 16).map(|n| Node::val("majorUnit", &n.to_string())));
            if log {
                scale.push(Node::val("logBase", "10"));
            }
            if v.on(40, 0x40) {
                scale.push(Node::val("orientation", "maxMin"));
            }
        }
        if let Some(c) = own.kid(0x1020) {
            for (key, at) in [("tickLblSkip", 2), ("tickMarkSkip", 4)] {
                // One stands for as many as fit.
                let every = Some(c.n(at)).filter(|n| *n > 1);
                kids.extend(every.map(|n| Node::val(key, &n.to_string())));
            }
            if c.on(6, 4) {
                scale.push(Node::val("orientation", "maxMin"));
            }
        }
        kids.push(Node::made("scaling", scale));
        // Where it crosses the other one, the other one says.
        let other = set.all(0x101d).find(|a| a.n(0) == u16::from(along));
        if let Some(v) = other.and_then(|o| o.kid(0x101f)) {
            if v.on(40, 0x80) {
                crosses = Node::val("crosses", "max");
            } else if let Some(n) = v.real(32).filter(|_| !v.on(40, 0x10)) {
                crosses = Node::val("crossesAt", &n.to_string());
            }
        } else if let Some(c) = other.and_then(|o| o.kid(0x1020)) {
            if c.on(6, 2) {
                crosses = Node::val("crosses", "max");
            } else if c.n(0) > 1 {
                crosses = Node::val("crossesAt", &c.n(0).to_string());
            } else if !second {
                crosses = Node::val("crosses", "autoZero");
            }
            let between = if c.on(6, 1) { "between" } else { "midCat" };
            kids.push(Node::val("crossBetween", between));
        }
        kids.push(crosses);
        // The line, and those across the chart, each with its look behind it.
        let mut line = None;
        let gone = gone(own);
        for pair in own.kids.windows(2).filter(|p| p[0].kind == 0x1021) {
            let look = Some(&pair[1]).filter(|k| k.kind == LINE);
            let look = || Node::made("spPr", vec![self.line(look, Some(0), false)]);
            match pair[0].n(0) {
                0 => line = Some(look()),
                1 => kids.push(Node::made("majorGridlines", vec![look()])),
                2 => kids.push(Node::made("minorGridlines", vec![look()])),
                _ => {}
            }
        }
        kids.push(line.unwrap_or_else(|| {
            Node::made(
                "spPr",
                vec![Node::made("ln", vec![solid(0)]).with("w", "9525")],
            )
        }));
        kids.extend(self.title(set, if along { 3 } else { 2 }));
        if let Some(own) = own.kid(0x104e) {
            kids.push(form(&(self.usual.code)(own.n(0))));
        }
        if gone && !plant("old-chart-hidden-axis-shown") {
            kids.push(Node::val("majorTickMark", "none"));
            kids.push(Node::val("tickLblPos", "none"));
        } else if let Some(tick) = own.kid(0x101e) {
            let mark = match tick.data.first() {
                Some(0) => "none",
                Some(1) => "in",
                Some(3) => "cross",
                _ => "out",
            };
            kids.push(Node::val("majorTickMark", mark));
            let beside = match tick.data.get(2) {
                Some(0) => "none",
                Some(1) => "low",
                Some(2) => "high",
                _ => "nextTo",
            };
            kids.push(Node::val("tickLblPos", beside));
            let color = (!tick.on(24, 1)).then(|| told(tick.long(4)).unwrap_or(0));
            // Left alone, the program turns them where they need it.
            let turn = (!tick.on(24, 0x20)).then(|| tick.n(28));
            kids.push(self.written(own.kid(FONT), color, turn));
        } else {
            kids.push(self.written(own.kid(FONT), None, None));
        }
        Node::made(kind, kids)
    }

    /// What is written over the chart or beside an axis: the text that names this place.
    fn title(&self, near: &Rec, link: u16) -> Option<Node> {
        let named = |t: &&Rec| t.kid(0x1027).is_some_and(|l| l.n(0) == link);
        let own = near.all(TEXT).find(named)?;
        let words = own.words(0).filter(|w| !w.trim().is_empty())?;
        let mut kids = vec![Node::made("tx", vec![self.rich(own, &words)])];
        let at = own.place(8).filter(|_| link == 1);
        kids.extend(at.map(|[x, y, ..]| layout([x, y, 0.0, 0.0], false)));
        Some(Node::made("title", kids))
    }
    fn rich(&self, own: &Rec, words: &str) -> Node {
        let mut kids = vec![body(Some(own.n(30)))];
        for line in words.split(['\n', '\r']) {
            let look = Node::made("pPr", vec![self.letters(own.kid(FONT), ink(own))]);
            let run = Node::made("r", vec![Node::said("t", line)]);
            kids.push(Node::made("p", vec![look, run]));
        }
        Node::made("rich", kids)
    }
    fn words(&self, own: &Rec) -> Node {
        self.written(own.kid(FONT), ink(own), Some(own.n(30)))
    }
    fn written(&self, font: Option<&Rec>, color: Option<Color>, turn: Option<u16>) -> Node {
        let look = Node::made("pPr", vec![self.letters(font, color)]);
        Node::made("txPr", vec![body(turn), Node::made("p", vec![look])])
    }
    fn letters(&self, font: Option<&Rec>, color: Option<Color>) -> Node {
        // What names none has that of all texts here, or else that of the workbook.
        let all = || {
            let mut pairs = self.chart.kids.windows(2);
            let own = pairs.find(|p| p[0].kind == 0x1024 && p[0].n(0) > 1)?;
            own[1].kid(FONT)
        };
        let font = (self.usual.font)(font.or_else(all).map_or(0, |f| f.n(0)));
        let font = font.unwrap_or_default();
        let kids = vec![
            solid(color.or(font.color).unwrap_or(0)),
            Node::made("latin", Vec::new()).with("typeface", &font.name),
        ];
        let on = |v| if v { "1" } else { "0" };
        Node::made("defRPr", kids)
            .with("sz", &(u32::from(font.size) * 10).to_string())
            .with("b", on(font.bold))
            .with("i", on(font.italic))
    }

    /// The look of a frame: its area and its line.
    fn look(&self, own: &Rec, usual: Option<Color>) -> Node {
        self.painted(own.kid(LINE), own.kid(AREA), own.kid(FILL), usual, false)
    }
    /// `usual` is the colour of a series that leaves it to the program.
    fn painted(
        &self,
        line: Option<&Rec>,
        area: Option<&Rec>,
        more: Option<&Rec>,
        usual: Option<Color>,
        lines: bool,
    ) -> Node {
        let mut kids = Vec::new();
        if !lines {
            let own = area.filter(|a| !a.on(10, 1));
            kids.push(match own {
                None => usual.map_or_else(|| solid(0xff_ffff), solid),
                Some(a) if a.n(8) == 0 => Node::made("noFill", Vec::new()),
                Some(a) => self.covered(a, more),
            });
        }
        kids.push(self.line(line, usual.filter(|_| lines).or(Some(0)), lines));
        Node::made("spPr", kids)
    }
    /// An area that is not empty. A blend or a colour the old palette doesn't have stands apart.
    fn covered(&self, area: &Rec, more: Option<&Rec>) -> Node {
        let front = told(area.long(0)).unwrap_or(0);
        let back = told(area.long(4)).unwrap_or(0xff_ffff);
        let own = |kind: u16| {
            let all = more?.data.get(8..)?.as_chunks::<6>().0;
            let own = all
                .iter()
                .take(100)
                .find(|p| u16::from_le_bytes([p[0], p[1]]) & 0x3fff == kind)?;
            Some(u32::from_le_bytes([own[2], own[3], own[4], own[5]]))
        };
        let color = |kind| match own(kind)? {
            n if n >> 24 == 8 => (self.usual.color)(n & 0xffff),
            n if n >> 24 & 0xfd == 0 => told(n),
            _ => None,
        };
        match own(0x0180) {
            Some(4..=8) => {
                let ends = [
                    color(0x0181).unwrap_or(front),
                    color(0x0183).unwrap_or(back),
                ];
                let turn = own(0x018b).map_or(0.0, |n| f64::from(n as i32) / 65_536.0);
                let stop = |(n, c): (usize, Color)| {
                    Node::made("gs", vec![ink_of(c)]).with("pos", &(n * 100_000).to_string())
                };
                let stops = ends.into_iter().rev().enumerate().map(stop).collect();
                let ang = (90.0 - turn).rem_euclid(360.0) * 60_000.0;
                let lin = Node::made("lin", Vec::new()).with("ang", &ang.round().to_string());
                Node::made("gradFill", vec![Node::made("gsLst", stops), lin])
            }
            Some(0) if area.n(8) == 1 => solid(color(0x0181).unwrap_or(front)),
            _ if area.n(8) == 1 => solid(front),
            _ => solid(crate::sheet::look::mixed(
                front,
                back,
                crate::sheet::xls::cover(u32::from(area.n(8))),
            )),
        }
    }
    fn line(&self, own: Option<&Rec>, usual: Option<Color>, series: bool) -> Node {
        let usual = usual.unwrap_or(0);
        let Some(own) = own.filter(|l| !l.on(8, 1)) else {
            return Node::made("ln", vec![solid(usual)]).with("w", "9525");
        };
        let dash = match own.n(4) {
            5 => return Node::made("ln", vec![Node::made("noFill", Vec::new())]),
            1 => "dash",
            2 => "sysDot",
            3 => "dashDot",
            4 => "lgDashDotDot",
            _ => "solid",
        };
        // Hairline, thin, medium and thick.
        let wide = match own.n(6) {
            0 => 9_525,
            1 => 19_050,
            2 => 28_575,
            _ if series => 9_525,
            _ => 6_350,
        };
        let color = told(own.long(0)).unwrap_or(usual);
        Node::made("ln", vec![solid(color), Node::val("prstDash", dash)])
            .with("w", &wide.to_string())
    }
}

/// A colour as it is saved: red first.
pub fn told(n: u32) -> Option<Color> {
    (n >> 24 & 0xfd == 0).then_some((n & 0xff) << 16 | n & 0xff00 | n >> 16 & 0xff)
}

pub fn ink(text: &Rec) -> Option<Color> {
    told(text.long(4)).filter(|_| !text.on(24, 1))
}

pub fn form(code: &str) -> Node {
    Node::made("numFmt", Vec::new())
        .with("formatCode", code)
        .with("sourceLinked", "0")
}

/// How far words are turned: up to 90 against the clock, from there on with it.
pub fn body(turn: Option<u16>) -> Node {
    let own = Node::made("bodyPr", Vec::new());
    let turn = match turn {
        Some(n @ 0..=90) => -i32::from(n),
        Some(n @ 91..=180) => i32::from(n) - 90,
        _ => return own,
    };
    own.with("rot", &(turn * 60_000).to_string())
}

pub fn layout(at: [f64; 4], inner: bool) -> Node {
    let mut kids = vec![Node::val("xMode", "edge"), Node::val("yMode", "edge")];
    if inner {
        kids.push(Node::val("layoutTarget", "inner"));
    }
    for (key, v) in ["x", "y", "w", "h"].into_iter().zip(at) {
        if v > 0.0 || matches!(key, "x" | "y") {
            kids.push(Node::val(key, &v.min(1.0).to_string()));
        }
    }
    Node::made("layout", vec![Node::made("manualLayout", kids)])
}

/// Whether an axis was taken away, with its numbers but not its title: its own line says so.
pub fn gone(axis: &Rec) -> bool {
    let line = |p: &&[Rec]| p[0].kind == 0x1021 && p[0].n(0) == 0 && p[1].kind == LINE;
    let own = axis.kids.windows(2).find(line);
    own.is_some_and(|p| !p[1].on(8, 4))
}

/// Where what is written at a point stands.
pub fn side(n: u16) -> Option<&'static str> {
    Some(match n {
        1 => "outEnd",
        2 => "inEnd",
        3 => "ctr",
        4 => "inBase",
        5 => "t",
        6 => "b",
        7 => "l",
        8 => "r",
        _ => return None,
    })
}

/// What a point says of itself, where no text names it.
pub fn attached(own: &Rec) -> Vec<Node> {
    vec![
        flag("showVal", own.on(0, 1)),
        flag("showPercent", own.on(0, 6)),
        flag("showCatName", own.on(0, 0x14)),
        flag("showSerName", own.on(0, 0x40)),
    ]
}

/// The cells a series names for what is of this kind, one area after the other: the number of the
/// sheet, first and last row, first and last column, from 0. Anything that has to be worked out
/// ends them.
pub fn areas(series: &Rec, kind: u8) -> Vec<[u16; 5]> {
    let mut all = Vec::new();
    let mut own = series.all(0x1051);
    let Some(own) = own.find(|k| k.data.first() == Some(&kind)) else {
        return all;
    };
    let mut at = 8;
    while let Some(&what) = own.data.get(at) {
        let n = |k: usize| own.n(at + 1 + k * 2);
        at += match what & 0x1f {
            // One cell and an area of another sheet.
            0x1a if what > 0x20 => {
                all.push([n(0), n(1), n(1), n(2) & 0xff, n(2) & 0xff]);
                7
            }
            0x1b if what > 0x20 => {
                all.push([n(0), n(1), n(2), n(3) & 0xff, n(4) & 0xff]);
                11
            }
            // Several of them, in brackets.
            0x09 if what > 0x20 => 3,
            0x06 if what > 0x20 => 7,
            0x10 | 0x15 if what < 0x20 => 1,
            _ => break,
        };
    }
    all
}

pub fn numbers(all: &BTreeMap<u32, Said>, many: usize, code: &str) -> Node {
    let number = |v: &Said| match v {
        Said::Number(n) => Some(n.to_string()),
        Said::Text(_) => None,
    };
    saved("numLit", all, many, number, code)
}

pub fn texts(all: &BTreeMap<u32, Said>, many: usize) -> Node {
    let text = |v: &Said| match v {
        Said::Text(t) => Some(t.clone()),
        Said::Number(n) => Some(n.to_string()),
    };
    saved("strLit", all, many, text, "")
}

pub fn saved(
    kind: &str,
    all: &BTreeMap<u32, Said>,
    many: usize,
    word: impl Fn(&Said) -> Option<String>,
    code: &str,
) -> Node {
    let many = many.max(all.keys().last().map_or(0, |n| *n as usize + 1));
    let mut kids = vec![
        Node::said("formatCode", code),
        Node::val("ptCount", &many.to_string()),
    ];
    kids.extend(all.iter().filter_map(|(i, v)| {
        let own = Node::made("pt", vec![Node::said("v", &word(v)?)]);
        Some(own.with("idx", &i.to_string()))
    }));
    Node::made(kind, kids)
}
