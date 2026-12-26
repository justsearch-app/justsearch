//! What is drawn while the orders are gone through, and with what: pens, areas, letters.
use super::{
    CLIPS, Color, From, LETTERS, Metafile, NUMBERS, OBJECTS, PARTS, PICTURES, Point, SAVES,
};
use crate::hidden::plant;
use crate::shapes::{font_name, known_signs};
use serde_json::{Value, json};

/// x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy)]
pub struct Turn([f64; 6]);

impl Turn {
    pub const NONE: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    pub fn of(&self, (x, y): Point) -> Point {
        let m = self.0;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }
    /// This one first, then the other.
    pub fn then(self, o: Self) -> Self {
        let (m, n) = (self.0, o.0);
        Self([
            m[0] * n[0] + m[1] * n[2],
            m[0] * n[1] + m[1] * n[3],
            m[2] * n[0] + m[3] * n[2],
            m[2] * n[1] + m[3] * n[3],
            m[4] * n[0] + m[5] * n[2] + n[4],
            m[4] * n[1] + m[5] * n[3] + n[5],
        ])
    }
    pub fn read(f: From<'_>, at: usize) -> Option<Self> {
        let mut m = [0.0; 6];
        for (i, v) in m.iter_mut().enumerate() {
            *v = f.f32(at + i * 4)?;
        }
        Some(Self(m))
    }
    /// How much larger it makes things, by their area.
    fn scale(&self) -> f64 {
        let m = self.0;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }
}

#[derive(Clone)]
pub struct Font {
    pub name: String,
    pub high: f64,
    pub turn: f64,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub struck: bool,
    pub signs: bool,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            name: "Arial".into(),
            high: -12.0,
            turn: 0.0,
            bold: false,
            italic: false,
            under: false,
            struck: false,
            signs: false,
        }
    }
}

#[derive(Clone)]
pub enum Tool {
    None,
    Pen(Option<(f64, Color, u8)>),
    Brush(Option<Color>),
    Font(Box<Font>),
}

#[derive(Clone)]
pub struct State {
    pub window: (Point, Point),
    pub port: (Point, Point),
    /// How many device points one unit makes where the unit is a real length; else by the windows.
    pub unit: Option<Point>,
    pub world: Turn,
    pub pen: Option<(f64, Color, u8)>,
    brush: Option<Color>,
    font: Font,
    pub ink: Color,
    pub paper: Color,
    pub opaque: bool,
    pub align: u32,
    pub winding: bool,
    /// Only what is dark in the brush takes away from what is there.
    pub masks: bool,
    pub at: Point,
    pub clip: Option<usize>,
    /// The cut that no later one takes back, only the state it was made in.
    pub firm: Option<usize>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            window: ((0.0, 0.0), (1.0, 1.0)),
            port: ((0.0, 0.0), (1.0, 1.0)),
            unit: Some((1.0, 1.0)),
            world: Turn::NONE,
            pen: Some((0.0, [0; 3], 0)),
            brush: Some([255; 3]),
            font: Font::default(),
            ink: [0; 3],
            paper: [255; 3],
            opaque: true,
            align: 0,
            winding: false,
            masks: false,
            at: (0.0, 0.0),
            clip: None,
            firm: None,
        }
    }
}

pub struct Play {
    pub out: Metafile,
    pub now: State,
    saved: Vec<State>,
    tools: Vec<Tool>,
    /// An outline that is being written, in points of the device.
    pub path: Option<Vec<f64>>,
    pub done: Vec<f64>,
    pub numbers: usize,
    letters: usize,
    /// The colour of a veil: laid over a place, taken off again where a pattern is dark, and laid
    /// over it once more, so that it stays there alone.
    veil: Option<Color>,
}

pub fn round(v: f64) -> f64 {
    let v = (v * 100.0).round() / 100.0;
    if v.is_finite() {
        v.clamp(-1e7, 1e7)
    } else {
        0.0
    }
}

pub fn shade(c: Color) -> Value {
    json!([c[0], c[1], c[2], 1000])
}

impl Play {
    pub fn new() -> Self {
        Self {
            out: Metafile::default(),
            now: State::default(),
            saved: Vec::new(),
            tools: Vec::new(),
            path: None,
            done: Vec::new(),
            numbers: 0,
            letters: 0,
            veil: None,
        }
    }
    pub fn turn(&self) -> Turn {
        let s = &self.now;
        let (sx, sy) = s.unit.unwrap_or_else(|| {
            let by = |port: f64, window: f64| if window == 0.0 { 1.0 } else { port / window };
            (by(s.port.1.0, s.window.1.0), by(s.port.1.1, s.window.1.1))
        });
        let (from, to) = (s.window.0, s.port.0);
        s.world.then(Turn([
            sx,
            0.0,
            0.0,
            sy,
            to.0 - from.0 * sx,
            to.1 - from.1 * sy,
        ]))
    }
    pub fn room(&self) -> bool {
        plant("metafile-without-limit")
            || self.out.parts.len() < PARTS && self.numbers < NUMBERS && self.letters < LETTERS
    }
    pub fn push(&mut self, mut part: Value) {
        if self.room() {
            part["clip"] = json!(self.now.clip);
            self.out.parts.push(part);
        }
    }

    /// Points of the file, then straight or bent lines between them.
    pub fn trace(&mut self, d: &mut Vec<f64>, points: &[Point], bent: bool, goes_on: bool) {
        let t = self.turn();
        let mut put = |op: f64, all: &[Point]| {
            d.push(op);
            for p in all {
                let (x, y) = t.of(*p);
                d.extend([round(x), round(y)]);
            }
        };
        let mut rest = points;
        if !goes_on && let Some((first, more)) = points.split_first() {
            put(0.0, &[*first]);
            rest = more;
        }
        if bent {
            for three in rest.as_chunks::<3>().0 {
                put(2.0, three);
            }
        } else {
            for p in rest {
                put(1.0, &[*p]);
            }
        }
        self.numbers += points.len() * 3;
    }
    /// An outline is painted at once, or kept while a path is being written.
    pub fn figure(&mut self, d: Vec<f64>, fill: bool, line: bool) {
        if let Some(path) = &mut self.path {
            if self.numbers < NUMBERS {
                path.extend(d);
            }
            return;
        }
        self.paint(&d, fill, line);
    }
    pub fn paint(&mut self, d: &[f64], fill: bool, line: bool) {
        let fill = self.now.brush.filter(|_| fill);
        let line = self.now.pen.filter(|_| line);
        if let (true, Some(veil), Some(dark)) = (self.now.masks, self.veil, fill) {
            let light = dark.iter().map(|v| u64::from(*v)).sum::<u64>() / 3;
            let thick = 1000 - light * 1000 / 255;
            let color = json!([veil[0], veil[1], veil[2], thick]);
            self.push(json!({"d": d, "fill": color, "even": !self.now.winding, "line": null}));
            return;
        }
        if d.is_empty() || fill.is_none() && line.is_none() {
            return;
        }
        let scale = self.turn().scale();
        let line = line.map(|(width, color, dash)| {
            json!({"color": shade(color), "width": round((width * scale).max(0.0)), "dash": dash})
        });
        self.push(
            json!({"d": d, "fill": fill.map(shade), "even": !self.now.winding, "line": line}),
        );
    }
    pub fn many(&mut self, counts: &[usize], mut points: &[Point], closed: bool) {
        let mut d = Vec::new();
        for n in counts {
            let Some((own, rest)) = points.split_at_checked(*n) else {
                break;
            };
            points = rest;
            self.trace(&mut d, own, false, false);
            if closed && !own.is_empty() {
                d.push(3.0);
            }
        }
        self.figure(d, closed, true);
    }
    pub fn rect(&self, l: Point, r: Point) -> Vec<f64> {
        let t = self.turn();
        let mut d = Vec::with_capacity(13);
        for (op, p) in [(0.0, l), (1.0, (r.0, l.1)), (1.0, r), (1.0, (l.0, r.1))] {
            let (x, y) = t.of(p);
            d.extend([op, round(x), round(y)]);
        }
        d.push(3.0);
        d
    }
    /// A box with round corners of the given size; as round as it goes it is an oval.
    pub fn rounded(&mut self, l: Point, r: Point, by: Point) {
        let (x0, x1, y0, y1) = (l.0.min(r.0), l.0.max(r.0), l.1.min(r.1), l.1.max(r.1));
        let rx = (by.0.abs() / 2.0).min((x1 - x0) / 2.0);
        let ry = (by.1.abs() / 2.0).min((y1 - y0) / 2.0);
        let (kx, ky) = (rx * 0.4477, ry * 0.4477);
        let mut d = Vec::new();
        self.trace(&mut d, &[(x0 + rx, y0), (x1 - rx, y0)], false, false);
        self.trace(
            &mut d,
            &[(x1 - kx, y0), (x1, y0 + ky), (x1, y0 + ry)],
            true,
            true,
        );
        self.trace(&mut d, &[(x1, y1 - ry)], false, true);
        self.trace(
            &mut d,
            &[(x1, y1 - ky), (x1 - kx, y1), (x1 - rx, y1)],
            true,
            true,
        );
        self.trace(&mut d, &[(x0 + rx, y1)], false, true);
        self.trace(
            &mut d,
            &[(x0 + kx, y1), (x0, y1 - ky), (x0, y1 - ry)],
            true,
            true,
        );
        self.trace(&mut d, &[(x0, y0 + ry)], false, true);
        self.trace(
            &mut d,
            &[(x0, y0 + ky), (x0 + kx, y0), (x0 + rx, y0)],
            true,
            true,
        );
        d.push(3.0);
        self.figure(d, true, true);
    }
    /// Part of an oval: 0 its line alone, 1 with a straight line across, 2 as a slice.
    pub fn arc(&mut self, l: Point, r: Point, from: Point, to: Point, kind: u8) {
        let c = ((l.0 + r.0) / 2.0, (l.1 + r.1) / 2.0);
        let (rx, ry) = ((r.0 - l.0).abs() / 2.0, (r.1 - l.1).abs() / 2.0);
        if rx == 0.0 || ry == 0.0 {
            return;
        }
        let angle = |p: Point| ((p.1 - c.1) / ry).atan2((p.0 - c.0) / rx);
        let (a, mut b) = (angle(from), angle(to));
        // Against the clock, on a page whose heights grow downwards.
        if b >= a {
            b -= std::f64::consts::TAU;
        }
        let points: Vec<Point> = (0..=48)
            .map(|i| a + (b - a) * f64::from(i) / 48.0)
            .map(|v| (c.0 + rx * v.cos(), c.1 + ry * v.sin()))
            .collect();
        let mut d = Vec::new();
        self.trace(&mut d, &points, false, false);
        if kind == 2 {
            self.trace(&mut d, &[c], false, true);
        }
        if kind > 0 {
            d.push(3.0);
        }
        self.figure(d, kind > 0, true);
    }

    /// What follows is only seen inside this outline, and inside the cut before it.
    pub fn clip(&mut self, d: &[f64], within: bool) {
        if d.is_empty() || self.out.clips.len() >= CLIPS || self.numbers > NUMBERS {
            return;
        }
        self.numbers += d.len();
        let within = if within { self.now.clip } else { self.now.firm };
        self.out.clips.push(json!({"d": d, "within": within}));
        self.now.clip = Some(self.out.clips.len() - 1);
    }

    pub fn words(
        &mut self,
        text: &str,
        at: Point,
        long: Option<f64>,
        shown: Option<(Point, Point)>,
        options: u32,
    ) {
        let t = self.turn();
        if options & 2 != 0
            && let Some((l, r)) = shown
        {
            let d = self.rect(l, r);
            self.push(json!({"d": d, "fill": shade(self.now.paper), "even": false, "line": null}));
        }
        let text = if self.now.font.signs {
            known_signs(text, &self.now.font.name)
        } else {
            text.to_owned()
        };
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        let at = if self.now.align & 1 != 0 {
            self.now.at
        } else {
            at
        };
        let font = self.now.font.clone();
        // A positive height is that of the whole line, a negative one that of the letters.
        let high = if font.high > 0.0 {
            font.high / 1.15
        } else {
            -font.high
        };
        let size = high * (t.0[2].hypot(t.0[3]));
        let long = long.unwrap_or(0.0);
        if self.now.align & 1 != 0 {
            self.now.at.0 += long;
        }
        if text.trim().is_empty() || size < 0.01 {
            return;
        }
        self.letters += text.len();
        let turned = t.0[1].atan2(t.0[0]).to_degrees() - font.turn;
        // From the top or the bottom of its line down to the line the letters stand on.
        let drop = match self.now.align & 24 {
            24 => 0.0,
            8 => -0.21 * size,
            _ => 0.91 * size,
        };
        let (sin, cos) = turned.to_radians().sin_cos();
        let (x, y) = t.of(at);
        self.push(json!({
            "t": text,
            "x": round(x - drop * sin),
            "y": round(y + drop * cos),
            "size": round(size),
            "long": round((long * t.0[0].hypot(t.0[1])).max(0.0)),
            "anchor": match self.now.align & 6 { 6 => 1, 2 => 2, _ => 0 },
            "turn": round(turned),
            "color": shade(self.now.ink),
            "font": font_name(&font.name),
            "bold": font.bold,
            "italic": font.italic,
            "under": font.under,
            "struck": font.struck,
        }));
    }

    /// A picture lies in the file as its description and its points.
    pub fn picture(
        &mut self,
        about: std::ops::Range<usize>,
        points: std::ops::Range<usize>,
        (l, r): (Point, Point),
        (rop, cut): (u32, [f64; 4]),
    ) {
        if self.out.pictures.len() >= PICTURES {
            return;
        }
        let t = self.turn();
        let (a, b) = (t.of(l), t.of(r));
        let same = self
            .out
            .pictures
            .iter()
            .position(|p| *p == (about.clone(), points.clone()));
        let n = same.unwrap_or(self.out.pictures.len());
        if same.is_none() {
            self.out.pictures.push((about, points));
        }
        // Masks: where the picture is white the ground stays, and where it is black.
        let mix = match rop {
            0x0088_00C6 => 1,
            0x00EE_0086 | 0x0066_0046 => 2,
            _ => 0,
        };
        self.push(json!({
            "picture": n,
            "at": [round(a.0.min(b.0)), round(a.1.min(b.1)), round((b.0 - a.0).abs()), round((b.1 - a.1).abs())],
            "over": [b.0 < a.0, b.1 < a.1],
            "mix": mix,
            "cut": cut,
        }));
    }
    /// A box filled without a picture: with the brush, black or white.
    pub fn block(&mut self, l: Point, r: Point, rop: u32) {
        if rop == 0x005A_0049 {
            self.veil = match self.veil {
                None if !plant("metafile-veil-lost") => self.now.brush,
                _ => None,
            };
        }
        let color = match rop {
            0x00F0_0021 => self.now.brush,
            0x0000_0042 => Some([0; 3]),
            0x00FF_0062 => Some([255; 3]),
            _ => None,
        };
        if let Some(c) = color {
            let d = self.rect(l, r);
            self.push(json!({"d": d, "fill": shade(c), "even": false, "line": null}));
        }
    }

    pub fn choose(&mut self, n: usize) {
        let grey = |v: u8| Tool::Brush(Some([v; 3]));
        let stock = n & 0x8000_0000 != 0;
        let tool = if stock {
            match n & 0xFF {
                0 => grey(255),
                1 => grey(192),
                2 => grey(128),
                3 => grey(64),
                4 => grey(0),
                5 => Tool::Brush(None),
                6 => Tool::Pen(Some((0.0, [255; 3], 0))),
                7 => Tool::Pen(Some((0.0, [0; 3], 0))),
                8 => Tool::Pen(None),
                _ => Tool::Font(Box::default()),
            }
        } else {
            self.tools.get(n).cloned().unwrap_or(Tool::None)
        };
        match tool {
            Tool::Pen(p) => self.now.pen = p,
            Tool::Brush(b) => self.now.brush = b,
            Tool::Font(f) => self.now.font = *f,
            Tool::None => {}
        }
    }
    pub fn keep(&mut self, n: usize, tool: Tool) {
        if n >= OBJECTS {
            return;
        }
        if self.tools.len() <= n {
            self.tools.resize(n + 1, Tool::None);
        }
        if let Some(place) = self.tools.get_mut(n) {
            *place = tool;
        }
    }
    /// The first place that is free, as the old format counts them.
    pub fn keep_next(&mut self, tool: Tool) {
        let free = self.tools.iter().position(|t| matches!(t, Tool::None));
        self.keep(free.unwrap_or(self.tools.len()), tool);
    }
    pub fn save(&mut self) {
        if self.saved.len() < SAVES {
            self.saved.push(self.now.clone());
        }
    }
    pub fn restore(&mut self, which: f64) {
        let left = if which < 0.0 {
            self.saved.len().saturating_sub(-which as usize)
        } else {
            (which as usize).saturating_sub(1)
        };
        if let Some(old) = self.saved.get(left).cloned() {
            self.now = old;
            self.saved.truncate(left);
        }
    }
}

pub fn dash(style: u32) -> u8 {
    match style & 0xF {
        1 => 3,
        2 => 1,
        3 | 4 => 4,
        _ => 0,
    }
}

pub fn pen(style: u32, width: f64, color: Color) -> Tool {
    Tool::Pen((style & 0xF != 5).then_some((width.abs(), color, dash(style))))
}

/// A pattern is shown by one colour: that of its lines, thinned.
pub fn brush(style: u32, color: Color) -> Tool {
    Tool::Brush(match style {
        0 => Some(color),
        2 => Some(color.map(|c| c / 3 + 170)),
        1 => None,
        _ => Some([200; 3]),
    })
}
